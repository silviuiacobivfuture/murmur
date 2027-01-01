//! What goes over the network, in packets and bytes. Alone in its file, so that
//! other tests do not slow down what is counted here.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::{
    fs,
    time::{Duration, Instant},
};

use common::{
    Machine, all_online, items, pair,
    raw::{Raw, hear},
    wire::{Line, Traffic, Wire},
};
use murmur_core::Policy;
use murmur_proto::{Event, Greeting, Item, PeerMessage, Request, Scope, Sender};
use tokio::time::{sleep, timeout};

fn message(to: &str, text: String) -> Request {
    Request::Send {
        from: Sender::User,
        to: to.parse().unwrap(),
        text,
        files: vec![],
        reply_to: None,
        next: String::new(),
        together: false,
        why: String::new(),
    }
}

async fn copy(machine: &Machine, text: &str) {
    let text = text.into();
    machine.ask(Request::CopyText { text }).await.unwrap();
}

/// Gives `machine` an agent "two" that takes messages at once.
async fn agent(machine: &Machine, name: &str) {
    machine.enable("s", "Two").await;
    let scope = Scope::Machine(name.parse().unwrap());
    let policy = Some(Policy::Auto);
    machine
        .loosen(&[], &[Request::SetPolicy { scope, policy }])
        .await;
}

async fn sees_agent(machine: &Machine) {
    let seen = |s: &murmur_proto::Status| s.machines.iter().any(|m| !m.agents.is_empty());
    machine.until("the agent", seen).await;
}

fn print(what: &str, traffic: Traffic) {
    println!(
        "{what}: {} packets, {} bytes",
        traffic.packets, traffic.bytes
    );
}

/// A machine that has nothing yet gets each entry about once, although four
/// others could send it.
#[tokio::test(flavor = "multi_thread")]
async fn entries_come_from_one_machine_and_not_from_all() {
    const CLIPS: u64 = 300;
    let wire = Wire::new(Line::default());
    let mut fleet = wire.fleet(5).await;
    fleet[4].stop().await;
    let text = "0123456789".repeat(100);
    for round in 0..CLIPS {
        copy(&fleet[0], &format!("{round} {text}")).await;
    }
    let before = wire.settled().await;
    fleet[4].resume().await;
    fleet[4].until("all online", all_online(5)).await;
    let caught_up = wire.settled_since(before).await;
    let once = CLIPS * text.len() as u64;
    assert!(caught_up.bytes > once, "{caught_up:?}");
    // From all four, it would be four times. A busy computer sends some of it again.
    assert!(caught_up.bytes < once * 3, "{caught_up:?}");

    // The same for something new while all are connected: 4 copies are needed.
    let before = wire.traffic();
    let large = "x".repeat(100_000);
    copy(&fleet[0], &large).await;
    let new = wire.settled_since(before).await;
    assert!(new.bytes > 4 * 100_000, "{new:?}");
    // From all, it would be 16. On a slow computer, one or two ask somebody else as well.
    assert!(new.bytes < 8 * 100_000, "{new:?}");
}

/// Entries still arrive if the machine that should pass them on cannot.
#[tokio::test(flavor = "multi_thread")]
async fn entries_take_another_way_if_the_first_one_is_cut() {
    let wire = Wire::new(Line::default());
    let fleet = wire.fleet(3).await;
    // Both ends go on thinking that they are connected for a while.
    wire.cut(&fleet[0], &fleet[1]);
    copy(&fleet[0], "the long way").await;
    let arrived = async {
        while !has_clip(&fleet[1], "the long way").await {
            sleep(Duration::from_millis(50)).await;
        }
    };
    // The connection counts as lost only after 15 seconds.
    timeout(Duration::from_secs(10), arrived).await.unwrap();
}

/// Between two machines nothing has to be confirmed or repeated.
#[tokio::test(flavor = "multi_thread")]
async fn a_small_change_takes_few_packets_and_rest_even_fewer() {
    let wire = Wire::new(Line::default());
    let fleet = wire.fleet(2).await;
    let before = wire.settled().await;
    for round in 0..20 {
        copy(&fleet[0], &format!("clip {round}")).await;
        sleep(Duration::from_millis(50)).await;
    }
    let clips = wire.settled_since(before).await;
    // One packet for each and one that confirms it. Reports would add two.
    assert!(clips.packets < 20 * 3, "{clips:?}");

    // Every 5 seconds one of them asks and the other one answers. If both ask at the same
    // moment, they go on so. A busy computer answers late, and then a packet is sent
    // twice. Needless traffic would be there every time.
    let mut spans = Vec::new();
    while spans.len() < 3 && !spans.iter().any(|idle: &Traffic| idle.packets <= 8) {
        let before = wire.traffic();
        sleep(Duration::from_secs(11)).await;
        let idle = wire.since(before);
        assert!(idle.packets > 0, "nothing keeps the connection alive");
        spans.push(idle);
    }
    assert!(spans.iter().any(|idle| idle.packets <= 8), "{spans:?}");
}

/// On a connection with a delay of 300 ms, waiting for the other machine's
/// greeting first would hold up every message by as much.
#[tokio::test(flavor = "multi_thread")]
async fn a_machine_says_what_it_has_without_being_asked() {
    let (a, mut b) = pair().await;
    b.stop().await;
    let raw = Raw::instead_of(&b);
    let address = a.addresses.lock().unwrap()[0];
    let peer = raw.connect(&a, address).await;
    let silent = async {
        let mut receive = peer.connection.accept_uni().await.unwrap();
        let greeting: Greeting = hear(&mut receive).await.unwrap();
        assert_eq!(greeting, Greeting::OWN);
        hear::<PeerMessage>(&mut receive).await.unwrap()
    };
    let said = timeout(Duration::from_secs(5), silent).await.unwrap();
    assert!(matches!(said, PeerMessage::Hello { .. }), "{said:?}");
}

/// While one machine is away, another one with two addresses must not make the
/// search for it start over each time it is found.
#[tokio::test(flavor = "multi_thread")]
async fn two_addresses_of_one_machine_do_not_cause_endless_searching() {
    let wire = Wire::new(Line::default());
    let mut fleet = wire.fleet(3).await;
    for _ in 0..2 {
        wire.show(&fleet[0], &fleet[1]).await;
    }
    fleet[2].stop().await;
    let is_away = |s: &murmur_proto::Status| s.machines.iter().any(|m| !m.online);
    fleet[0].until("one away", is_away).await;
    let before = wire.traffic();
    sleep(Duration::from_secs(5)).await;
    let search = wire.since(before);
    assert!(search.packets < 500, "{search:?}");
}

async fn has_clip(machine: &Machine, wanted: &str) -> bool {
    let (before, limit) = (None, 5);
    let history = machine
        .ask(Request::History {
            before,
            limit,
            with: None,
        })
        .await;
    let is_wanted = |item: &Item| matches!(&item.event, Event::ClipText(text) if text == wanted);
    items(history.unwrap()).iter().any(is_wanted)
}

/// Prints everything worth comparing between two versions.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "takes minutes and checks nothing"]
async fn measure() {
    for count in [2, 5, 10] {
        let wire = Wire::new(Line::default());
        let mut fleet = wire.fleet(count).await;
        println!("--- {count} machines");
        print("formed", wire.settled().await);
        agent(&fleet[1], "m1").await;
        sees_agent(&fleet[0]).await;
        let mut before = wire.settled().await;

        copy(&fleet[0], "one clip").await;
        let after = wire.settled().await;
        print("a clip", wire.since(before));
        before = after;
        for round in 0..10 {
            let send = message("two@m1", format!("hello {round}"));
            let wait = Request::Wait {
                claude_session: "s".into(),
            };
            let (sent, got) = tokio::join!(fleet[0].ask(send), fleet[1].ask(wait));
            sent.unwrap();
            got.unwrap();
        }
        fleet[1].receive("s").await;
        let after = wire.settled().await;
        print("10 messages, delivered", wire.since(before));
        before = after;
        for round in 0..10 {
            let turn = Request::Turn {
                claude_session: "s".into(),
                working: round % 2 == 0,
                by_user: true,
                activity: Some(format!("step {round}")),
                title: None,
                answer: None,
                end: None,
            };
            fleet[1].ask(turn).await.unwrap();
        }
        let after = wire.settled().await;
        print("10 activity changes", wire.since(before));
        before = after;
        sleep(Duration::from_secs(10)).await;
        print("10 s idle", wire.since(before));

        let last = fleet.len() - 1;
        fleet[last].stop().await;
        for round in 0..1000 {
            copy(&fleet[0], &format!("clip {round} {}", "text ".repeat(40))).await;
        }
        let before = wire.settled().await;
        fleet[last].resume().await;
        for other in 0..last {
            wire.show(&fleet[other], &fleet[last]).await;
        }
        let start = Instant::now();
        fleet[last].until("all online", all_online(count)).await;
        let after = wire.settled().await;
        println!("caught up in less than {:?}", start.elapsed());
        print("1000 entries caught up", wire.since(before));
        let before = after;
        fleet[last].stop().await;
        fleet[last].resume().await;
        fleet[last].until("all online", all_online(count)).await;
        wire.settled().await;
        print("unchanged reconnect", wire.since(before));
    }
}

/// Time from sending to delivery, and a file next to messages.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "takes minutes and checks nothing"]
async fn measure_slow_lines() {
    let line = |delay, lose, rate| Line {
        delay: Duration::from_millis(delay),
        lose,
        rate,
    };
    for (name, line) in [
        ("direct", line(0, 0, 0)),
        ("100 ms round trip", line(50, 0, 0)),
        ("300 ms round trip", line(150, 0, 0)),
        ("100 ms, 2 % lost", line(50, 50, 0)),
        ("40 ms, 2 MB/s", line(20, 0, 2_000_000)),
    ] {
        println!("--- {name}");
        let wire = Wire::new(line);
        let mut fleet = wire.fleet(2).await;
        agent(&fleet[1], "m1").await;
        sees_agent(&fleet[0]).await;
        let mut times = Vec::new();
        for _ in 0..15 {
            times.push(deliver(&fleet, "x").await);
        }
        times.sort_unstable();
        println!(
            "send to delivery: median {:?}, worst {:?}",
            times[7], times[14]
        );

        // Queued while the other machine is away. It then dials.
        fleet[1].stop().await;
        fleet[0]
            .ask(message("two@m1", "queued".into()))
            .await
            .unwrap();
        fleet[1].resume().await;
        let start = Instant::now();
        fleet[1].enable("s", "Two").await;
        let wait = Request::Wait {
            claude_session: "s".into(),
        };
        fleet[1].ask(wait).await.unwrap();
        println!("restart to delivery: {:?}", start.elapsed());

        let size = if line.delay.is_zero() {
            400_000_000
        } else {
            20_000_000
        };
        let path = fleet[0].folder.path().join("big");
        fs::write(&path, vec![7; size]).unwrap();
        let start = Instant::now();
        let files = vec![path];
        fleet[0].ask(Request::CopyFiles { files }).await.unwrap();
        let imported = start.elapsed();
        let mut slowest = Duration::ZERO;
        let before = wire.traffic();
        let started = |s: &murmur_proto::Status| !s.transfers.is_empty();
        fleet[1].until("the file starts", started).await;
        while !fleet[1].status().await.transfers.is_empty() {
            slowest = slowest.max(deliver(&fleet, "x").await);
        }
        let took = start.elapsed() - imported;
        println!(
            "file: {:.1} MB/s, {:.3} times its size, slowest message next to it {slowest:?}",
            size as f64 / took.as_secs_f64() / 1e6,
            wire.since(before).bytes as f64 / size as f64,
        );
    }
}

async fn deliver(fleet: &[Machine], text: &str) -> Duration {
    let wait = Request::Wait {
        claude_session: "s".into(),
    };
    let start = Instant::now();
    let send = message("two@m1", text.into());
    let (sent, got) = tokio::join!(fleet[0].ask(send), fleet[1].ask(wait));
    sent.unwrap();
    got.unwrap();
    start.elapsed()
}

/// Sends a file over a connection that loses packets, and returns how long it
/// took.
async fn lossy(fast: bool) -> Duration {
    let wire = Wire::new(Line {
        delay: Duration::from_millis(15),
        lose: 67,
        rate: 0,
    });
    let fleet = wire.fleet(2).await;
    if fast {
        let request = Request::SetFastSending { enabled: true };
        fleet[0].ask(request).await.unwrap();
        assert!(fleet[0].status().await.fast_sending);
        assert!(!fleet[1].status().await.fast_sending);
        // The connection is closed and opened again.
        sleep(Duration::from_millis(300)).await;
        for machine in &fleet {
            machine.until("online again", all_online(2)).await;
        }
    }
    let path = fleet[0].folder.path().join("big");
    fs::write(&path, vec![7; 3_000_000]).unwrap();
    let start = Instant::now();
    let files = vec![path];
    fleet[0].ask(Request::CopyFiles { files }).await.unwrap();
    // The transfer itself can be over before a busy machine looks at it once.
    let received = fleet[1].folder.path().join("data/files/received");
    let is_here = || {
        let all = fs::read_dir(&received).into_iter().flatten().flatten();
        all.map(|file| file.path())
            .any(|path| path.extension().is_none())
    };
    let arrived = async {
        while !is_here() {
            sleep(Duration::from_millis(5)).await;
        }
    };
    let arrived = timeout(common::PATIENCE, arrived).await;
    arrived.expect("the file never arrived");
    start.elapsed()
}

#[tokio::test(flavor = "multi_thread")]
async fn the_faster_way_of_sending_copes_with_lost_packets() {
    // Work of others on the computer slows both down, so one good try is enough.
    let mut tries = Vec::new();
    for _ in 0..3 {
        // Each has a network of its own.
        let (standard, fast) = tokio::join!(lossy(false), lossy(true));
        println!("3 MB with 1.5 % lost: {standard:?}, faster {fast:?}");
        if fast * 2 < standard {
            return;
        }
        tries.push((standard, fast));
    }
    panic!("never twice as fast: {tries:?}");
}
