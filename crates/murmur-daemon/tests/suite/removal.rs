//! Machines that were removed, or speak another version.

use std::{fs, time::Duration};

use crate::common::{
    Addresses, Machine, PASSWORD, all_online, items, pair,
    raw::{Raw, closed_within, hear, hello, now, say},
};
use murmur_pair::Verifier;
use murmur_proto::{
    Activity, Event, FileAnswer, FileRequest, Greeting, PeerAsk, PeerMessage, Reply, Request,
    Status,
};
use tokio::time::{Instant, timeout, timeout_at};

fn remove(name: &str) -> Request {
    Request::RemoveMachine {
        machine: name.parse().unwrap(),
    }
}

/// Counts problems and other news a screen gets in this time.
async fn news(machine: &Machine, time: Duration) -> (usize, usize) {
    let mut client = machine.client().await;
    client.request(&Request::Subscribe).await.unwrap();
    let (mut problems, mut others) = (0, 0);
    let end = Instant::now() + time;
    while let Ok(next) = timeout_at(end, client.next()).await {
        match next.unwrap() {
            Reply::Activity(Activity::Problem(_)) => problems += 1,
            _ => others += 1,
        }
    }
    (problems, others)
}

fn has(code: &str) -> impl Fn(&Status) -> bool {
    move |status| status.problems.iter().any(|problem| problem.code == code)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_machine_removed_while_it_was_off_says_so_and_stays_calm() {
    let (a, mut b) = pair().await;
    b.stop().await;
    a.ask(remove("beta")).await.unwrap();
    b.resume().await;
    let status = b.until("refused", has("net.not_member")).await;
    let problem = &status.problems[0];
    assert!(problem.message.contains("alpha"), "{problem:?}");
    assert!(problem.fix.contains("leave"));
    let (problems, others) = news(&b, Duration::from_millis(1500)).await;
    // The news of the first refusal may still be on its way.
    assert!(problems <= 1, "the Human was told {problems} times");
    assert!(others < 10, "{others} updates without any change");

    // The advice works.
    b.ask(Request::Leave).await.unwrap();
    b.until_left().await;
    b.join("beta", PASSWORD).await.unwrap();
    a.until("beta back", all_online(2)).await;
    b.until("no problems", |s| s.problems.is_empty()).await;
}

/// A removed machine that keeps its connection, does not read, and still talks.
#[tokio::test(flavor = "multi_thread")]
async fn a_removed_machine_is_cut_off_whatever_it_does() {
    let (a, mut b) = pair().await;
    b.stop().await;
    let address = a.addresses.lock().unwrap()[0];
    let raw = Raw::instead_of(&b);
    let peer = raw.connect(&a, address).await;
    let (mut send, _unread) = hello(&peer).await;
    a.until("beta back", all_online(2)).await;
    let secret = a.folder.path().join("secret");
    fs::write(&secret, "x").unwrap();
    let files = vec![secret];
    a.ask(Request::CopyFiles { files }).await.unwrap();
    let history = Request::History {
        before: None,
        limit: 50,
        with: None,
    };
    let shared = items(a.ask(history).await.unwrap());
    let hash = shared.iter().find_map(|item| match &item.event {
        Event::ClipFiles(files) => Some(files[0].hash),
        _ => None,
    });
    // More than the connection can hold, so that sending gets stuck.
    for _ in 0..18 {
        let text = "x".repeat(BIG_TEXT);
        a.ask(Request::CopyText { text }).await.unwrap();
    }

    a.ask(remove("beta")).await.unwrap();
    let bytes = Verifier::create("attacker chosen words").unwrap();
    let evil = PeerMessage::Verifier {
        changed: now() + 1000,
        bytes: bytes.to_bytes().to_vec(),
    };
    // The connection may already be gone.
    let evil = murmur_proto::encode(&evil).unwrap();
    let _ = murmur_net::write_frame(&mut send, &evil).await;
    let request = async {
        let (mut send, mut receive) = peer.connection.open_bi().await.ok()?;
        let request = FileRequest {
            hash: hash.unwrap(),
            offset: 0,
        };
        let bytes = murmur_proto::encode(&PeerAsk::File(request)).unwrap();
        murmur_net::write_frame(&mut send, &bytes).await.ok()?;
        hear::<FileAnswer>(&mut receive).await.ok()
    };
    let answer = timeout(Duration::from_secs(8), request).await.unwrap();
    assert!(!matches!(answer, Some(FileAnswer::Follows)), "{answer:?}");
    assert!(closed_within(&peer, Duration::from_secs(6)).await);

    let c = Machine::start(&a.addresses).await;
    let through = address;
    let code = c.join_at(through, "gamma", "attacker chosen words").await;
    assert_eq!(code.unwrap_err().failure().code, "pair.rejected");
}

const BIG_TEXT: usize = 500 * 1024;

#[tokio::test(flavor = "multi_thread")]
async fn both_machines_learn_which_one_must_be_updated() {
    let addresses = Addresses::default();
    let a = Machine::start(&addresses).await;
    a.create("alpha").await;
    let mut b = Machine::start(&addresses).await;
    b.join("beta", PASSWORD).await.unwrap();
    let address = addresses.lock().unwrap()[0];
    b.stop().await;
    a.until("beta offline", |s| !all_online(2)(s)).await;

    let raw = Raw::instead_of(&b);
    let newer = Greeting {
        oldest: Greeting::OWN.newest + 1,
        newest: Greeting::OWN.newest + 1,
    };
    let older = Greeting {
        oldest: 0,
        newest: Greeting::OWN.oldest - 1,
    };
    let cases = [
        (newer, "net.outdated_here", 3),
        (older, "net.outdated_there", 2),
    ];
    for (greeting, code, reason) in cases {
        let peer = raw.connect(&a, address).await;
        // The answer may be gone already when the connection is closed.
        let mut send = peer.connection.open_uni().await.unwrap();
        say(&mut send, &greeting).await;
        assert!(closed_within(&peer, Duration::from_secs(5)).await);
        let status = a.until(code, has(code)).await;
        let message = &status.problems[0].message;
        assert!(message.contains("beta"), "{message}");
        match peer.connection.close_reason() {
            Some(quinn::ConnectionError::ApplicationClosed(close)) => {
                assert_eq!(close.error_code, quinn::VarInt::from_u32(reason));
            }
            other => panic!("unexpected {other:?}"),
        }
    }
}

/// Every connection fails at once, but not in a loop.
#[tokio::test(flavor = "multi_thread")]
async fn a_machine_that_never_works_is_tried_less_and_less() {
    let (mut a, mut b) = pair().await;
    b.stop().await;
    a.stop().await;
    let raw = Raw::instead_of(&b);
    let address = raw.endpoint.port().local_address().unwrap();
    b.addresses.lock().unwrap().push(address);
    a.resume().await;
    let mut tries = 0;
    let end = Instant::now() + Duration::from_secs(3);
    while let Ok(accepted) = timeout_at(end, raw.accept()).await {
        let Ok(peer) = accepted else { continue };
        if peer.connection.accept_uni().await.is_ok() {
            tries += 1;
            peer.connection.close(9_u32.into(), b"");
        }
    }
    assert!((1..=3).contains(&tries), "{tries} connections");
    assert_eq!(a.status().await.machines.len(), 2);
}

/// Gamma was removed, did not know it, and removed beta afterwards.
#[tokio::test(flavor = "multi_thread")]
async fn a_removal_by_a_removed_machine_is_undone() {
    let (mut a, mut b) = pair().await;
    let mut c = Machine::start(&a.addresses).await;
    c.join("gamma", PASSWORD).await.unwrap();
    for machine in [&a, &b, &c] {
        machine.until("all online", all_online(3)).await;
    }
    b.stop().await;
    c.stop().await;
    a.ask(remove("gamma")).await.unwrap();
    a.stop().await;

    c.resume().await;
    b.resume().await;
    c.until("beta online", |s| {
        s.machines.iter().filter(|m| m.online).count() == 2
    })
    .await;
    c.ask(remove("beta")).await.unwrap();
    // On a busy computer gamma may cut beta off before beta hears why.
    let told = |s: &Status| has("session.removed")(s) || has("net.not_member")(s);
    b.until("removed", told).await;
    c.stop().await;

    a.resume().await;
    b.until("a member again", all_online(2)).await;
    a.until("beta online", all_online(2)).await;
    let text = "back".into();
    b.ask(Request::CopyText { text }).await.unwrap();
}
