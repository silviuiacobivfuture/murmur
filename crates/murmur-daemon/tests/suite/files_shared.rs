//! A large file that more than one machine has.

use std::{
    fs,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use crate::{
    common::{
        Machine, PASSWORD, PATIENCE, all_online, pair,
        raw::{Raw, hear, say, try_hello},
    },
    files::{contents, copy, stored},
};
use murmur_net::Peer;
use murmur_proto::{Attachment, FileAnswer, PeerAsk, Reply, Request};
use murmur_store::CHUNK;
use tokio::time::{sleep, timeout};

/// What a machine does that says it has the file.
#[derive(Clone, Copy, PartialEq)]
enum Manner {
    Silent,
    /// Sends something else.
    Wrong,
    Slow,
}

/// What was asked of it.
#[derive(Debug, Default)]
struct Served {
    offsets: Vec<u64>,
    /// With which code each was told to stop.
    stops: Vec<u64>,
}

async fn serve(peer: Peer, manner: Manner, served: Arc<Mutex<Served>>) {
    while let Ok((mut send, mut receive)) = peer.connection.accept_bi().await {
        let served = served.clone();
        tokio::spawn(async move {
            let Ok(PeerAsk::File(request)) = hear::<PeerAsk>(&mut receive).await else {
                return;
            };
            served.lock().unwrap().offsets.push(request.offset);
            say(&mut send, &FileAnswer::Follows).await;
            let whole = contents();
            let rest = &whole[request.offset as usize..];
            for chunk in rest.chunks(CHUNK) {
                let sent = match manner {
                    Manner::Silent => break,
                    Manner::Wrong => send.write_all(&vec![1; chunk.len()]).await,
                    Manner::Slow => {
                        sleep(Duration::from_millis(300)).await;
                        send.write_all(chunk).await
                    }
                };
                if sent.is_err() {
                    break;
                }
            }
            if let Ok(Some(code)) = send.stopped().await {
                served.lock().unwrap().stops.push(code.into_inner());
            }
        });
    }
}

/// Gamma asks for a file that two machines have. The one that it asks first behaves in
/// this manner. Returns how long it took.
async fn fetch(manner: Manner) -> (Duration, Arc<Mutex<Served>>) {
    let (a, b) = pair().await;
    let file = copy(&a, "large.bin", &contents()).await;
    let mut c = Machine::start(&a.addresses).await;
    c.join("gamma", PASSWORD).await.unwrap();
    c.until("all three online", all_online(3)).await;
    c.stop().await;
    let is_there = async {
        while !stored(&b, &file, "").exists() {
            sleep(Duration::from_millis(20)).await;
        }
    };
    timeout(PATIENCE, is_there).await.unwrap();
    forget(&c, &file);

    // Machines are asked in the order of their IDs.
    let (mut first, _second) = match Raw::id_of(&a) < Raw::id_of(&b) {
        true => (a, b),
        false => (b, a),
    };
    first.stop().await;
    let raw = Raw::instead_of(&first);
    c.resume().await;
    let served = Arc::<Mutex<Served>>::default();
    let greeted = async {
        loop {
            let peer = raw.find(&c).await;
            if let Some(streams) = try_hello(&peer).await {
                return (peer, streams);
            }
            sleep(Duration::from_millis(50)).await;
        }
    };
    let (peer, _streams) = timeout(PATIENCE, greeted).await.unwrap();
    tokio::spawn(serve(peer, manner, served.clone()));
    c.until("both are there", all_online(3)).await;

    let started = Instant::now();
    let save = Request::SaveFile {
        hash: file.hash,
        folder: c.folder.path().to_owned(),
        packed: false,
    };
    let saved = timeout(PATIENCE, c.ask(save)).await;
    let Reply::Saved { path } = saved.expect("it waits for one machine").unwrap() else {
        panic!("not saved");
    };
    assert!(fs::read(path).unwrap() == contents(), "it is another file");
    (started.elapsed(), served)
}

/// Gamma has nothing of the file, and gets it only when somebody asks.
fn forget(machine: &Machine, file: &Attachment) {
    for extension in ["", "part"] {
        let _ = fs::remove_file(stored(machine, file, extension));
    }
    fs::write(stored(machine, file, "gone"), "").unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn another_machine_sends_what_a_silent_one_does_not() {
    let (_, served) = fetch(Manner::Silent).await;
    let served = served.lock().unwrap();
    assert_eq!(served.offsets.first(), Some(&0), "{served:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_slow_machine_gets_help_and_is_told_that_it_is_enough() {
    let (took, served) = fetch(Manner::Slow).await;
    // Alone it needs 300 ms for each of 39 chunks.
    assert!(took < Duration::from_secs(11), "{took:?}");
    let told = async {
        while served.lock().unwrap().stops.is_empty() {
            sleep(Duration::from_millis(20)).await;
        }
    };
    timeout(PATIENCE, told).await.unwrap();
    let served = served.lock().unwrap();
    assert!(served.stops.iter().all(|code| *code == 1), "{served:?}");
}

/// The hash is over the whole file, so one that lies cannot spoil it for the others.
#[tokio::test(flavor = "multi_thread")]
async fn wrong_parts_are_thrown_away_and_the_file_comes_from_another() {
    let (_, served) = fetch(Manner::Wrong).await;
    assert!(!served.lock().unwrap().offsets.is_empty());
}
