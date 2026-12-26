//! A daemon that runs for months must not collect anything on the way. Alone in
//! its file, because it counts what the whole process has open.
#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::{fs, time::Duration};

use common::{Machine, all_online, pair, raw::Raw, raw::hello};
use murmur_client::{Lines, Stream};
use murmur_proto::{Reply, Request};
use tokio::{
    net::UnixStream,
    time::{Instant, sleep},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Open {
    tasks: usize,
    files: usize,
}

fn open() -> Open {
    Open {
        tasks: tokio::runtime::Handle::current()
            .metrics()
            .num_alive_tasks(),
        files: fs::read_dir("/proc/self/fd").unwrap().count(),
    }
}

/// The lowest counts seen until nothing has changed for a moment.
async fn settled() -> Open {
    let mut now = open();
    let mut quiet = Instant::now();
    while quiet.elapsed() < Duration::from_millis(400) {
        sleep(Duration::from_millis(10)).await;
        if open() != now {
            (now, quiet) = (open(), Instant::now());
        }
    }
    now
}

async fn returns_to(before: Open, what: &str) {
    // The daemon keeps dialling the machine that is away. On a busy computer
    // those attempts can overlap for a while.
    let end = Instant::now() + Duration::from_secs(40);
    loop {
        let now = open();
        if now.tasks <= before.tasks && now.files <= before.files {
            return;
        }
        assert!(Instant::now() < end, "{what}: {before:?} became {now:?}");
        sleep(Duration::from_millis(20)).await;
    }
}

async fn connect(machine: &Machine) -> Lines<Stream> {
    Lines::new(UnixStream::connect(machine.socket()).await.unwrap())
}

#[tokio::test(flavor = "multi_thread")]
async fn everything_that_comes_and_goes_leaves_nothing_behind() {
    let (a, mut b) = pair().await;
    b.stop().await;
    a.until("beta offline", |s| !all_online(2)(s)).await;
    a.enable("sa", "One").await;
    let raw = Raw::instead_of(&b);
    let address = a.addresses.lock().unwrap()[0];
    let before = settled().await;

    // Clients that ask, wait, subscribe or say nothing, and then vanish.
    for round in 0..300 {
        let mut client = connect(&a).await;
        let request = match round % 4 {
            0 => Request::Status,
            1 => Request::Subscribe,
            2 => Request::Wait {
                claude_session: format!("s{round}"),
            },
            _ => continue,
        };
        client.write(&request).await.unwrap();
        if round % 8 < 2 {
            let _: Option<Reply> = client.read().await.unwrap();
        }
    }
    returns_to(before, "clients").await;
    // Their end must be noticed even when nothing else happens.
    for _ in 0..50 {
        let mut client = connect(&a).await;
        client.write(&Request::Subscribe).await.unwrap();
        let _: Option<Reply> = client.read().await.unwrap();
    }
    returns_to(before, "subscribers").await;

    // Too many at once get a clear answer, and the rest is served again.
    let mut many = Vec::new();
    let refused = loop {
        let mut client = connect(&a).await;
        client.write(&Request::Status).await.unwrap();
        match client.read().await.unwrap() {
            Some(Reply::Failed(failure)) => break failure,
            Some(_) => many.push(client),
            None => panic!("no answer"),
        }
        assert!(many.len() < 1000, "there is no limit");
    };
    assert_eq!(refused.code, "daemon.busy");
    drop(many);
    returns_to(before, "many clients").await;

    for round in 0..200 {
        let peer = raw.connect(&a, address).await;
        if round % 2 == 0 {
            let _streams = hello(&peer).await;
        }
        peer.connection.close(0_u32.into(), b"");
        // Before it notices, it would refuse another connection as a duplicate.
        a.until("beta gone", |s| !all_online(2)(s)).await;
    }
    returns_to(before, "members").await;

    for _ in 0..100 {
        let peer = raw.endpoint.connect_to_pair(address, None).await.unwrap();
        peer.connection.close(0_u32.into(), b"");
    }
    returns_to(before, "strangers").await;
    assert_eq!(a.status().await.machines.len(), 2);
}
