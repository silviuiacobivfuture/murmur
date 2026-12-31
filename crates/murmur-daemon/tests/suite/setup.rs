//! Creating, joining and leaving, also when interrupted or among strangers.

use std::{fs, time::Duration};

use crate::common::{
    Addresses, Machine, PASSWORD, all_online, items, pair,
    raw::{Raw, closed_within},
};
use murmur_proto::{Event, Reply, Request, Secret};

fn create() -> Request {
    Request::CreateRoom {
        room: "home".parse().unwrap(),
        machine: "alpha".parse().unwrap(),
        password: Some(Secret(PASSWORD.into())),
        another: false,
        pin: murmur_proto::FirstPin::None,
    }
}

/// The room file is written last. Each case is what the folder can hold if
/// the computer loses power before that.
#[tokio::test(flavor = "multi_thread")]
async fn an_interrupted_setup_can_simply_be_repeated() {
    let mut a = Machine::start(&Addresses::default()).await;
    let data = a.folder.path().join("data");
    a.ask(create()).await.unwrap();
    let interruptions: [fn(&std::path::Path); 4] = [
        // Everything but the room file.
        |_| {},
        |data| fs::remove_dir_all(data.join("files")).unwrap(),
        // A database that was only begun.
        |data| fs::write(data.join("murmur.db"), "half").unwrap(),
        |data| fs::write(data.join("session.new"), "{\"sess").unwrap(),
    ];
    for interrupt in interruptions {
        a.stop().await;
        fs::remove_file(data.join("session.json")).unwrap();
        interrupt(&data);
        a.resume().await;
        assert_eq!(a.status().await.room, None);
        a.ask(create()).await.unwrap();
        a.stop().await;
        a.resume().await;
        assert!(a.status().await.room.is_some());
    }
}

/// The last step fails while the daemon keeps running.
#[tokio::test(flavor = "multi_thread")]
async fn a_failed_setup_leaves_no_half_room() {
    let a = Machine::start(&Addresses::default()).await;
    let obstacle = a.folder.path().join("data/session.new");
    fs::create_dir(&obstacle).unwrap();
    assert_eq!(a.code(create()).await, "daemon.storage");
    assert_eq!(a.status().await.room, None);
    fs::remove_dir(&obstacle).unwrap();
    a.ask(create()).await.unwrap();
    assert_eq!(a.status().await.machines.len(), 1);
}

/// `profile.rs` tests each point; this one shows that the daemon finishes.
#[tokio::test(flavor = "multi_thread")]
async fn an_interrupted_leave_is_finished_at_the_next_start() {
    let (_a, mut b) = pair().await;
    let data = b.folder.path().join("data");
    b.stop().await;
    let key = fs::read(data.join("machine.key")).unwrap();
    fs::rename(data.join("session.json"), data.join("leaving.json")).unwrap();
    b.resume().await;
    assert_eq!(b.status().await.room, None);
    assert_ne!(fs::read(data.join("machine.key")).unwrap(), key);
    assert!(!data.join("murmur.db").exists() && !data.join("leaving.json").exists());
    b.join("beta-again", PASSWORD).await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn silent_strangers_are_sent_away_and_block_nobody() {
    let addresses = Addresses::default();
    let a = Machine::start(&addresses).await;
    a.create("alpha").await;
    let address = addresses.lock().unwrap()[0];
    let raw = Raw::stranger(5);
    let mut silent = Vec::new();
    for _ in 0..20 {
        silent.push(raw.endpoint.connect_to_pair(address, None).await.unwrap());
    }
    // One of them opens a stream and then says nothing more.
    let (mut send, _receive) = silent[0].connection.open_bi().await.unwrap();
    send.write_all(&[0]).await.unwrap();

    // Asked while all of them are there. How long joining takes would only tell how busy
    // this computer is, since it stretches the password.
    let b = Machine::start(&addresses).await;
    let found = b.ask(Request::FindRooms).await.unwrap();
    let is_there = |peer: &murmur_net::Peer| peer.connection.close_reason().is_none();
    assert!(silent.iter().any(is_there), "they were gone before");
    assert!(
        matches!(&found, Reply::Rooms { rooms, .. } if rooms.len() == 1),
        "{found:?}"
    );
    b.join("beta", PASSWORD).await.unwrap();
    a.until("both online", all_online(2)).await;
    for peer in &silent {
        assert!(closed_within(peer, Duration::from_secs(12)).await);
    }
}

/// Gamma is in no list, like a machine with a tag in the tailnet.
#[tokio::test(flavor = "multi_thread")]
async fn a_machine_nobody_can_find_joins_by_address_and_stays_reachable() {
    let (a, b) = pair().await;
    let through = a.addresses.lock().unwrap()[0];
    a.ask(Request::CopyText { text: "hi".into() })
        .await
        .unwrap();
    let mut c = Machine::start(&Addresses::default()).await;
    let Reply::Rooms { rooms, silent } = c.ask(Request::FindRooms).await.unwrap() else {
        panic!("no answer");
    };
    assert!(rooms.is_empty() && silent.is_empty());
    let wrong = c.join_at(through, "gamma", "wrong horse battery").await;
    assert_eq!(wrong.unwrap_err().failure().code, "pair.rejected");
    c.join_at(through, "gamma", PASSWORD).await.unwrap();
    assert_eq!(c.status().await.room.unwrap().as_str(), "home");
    let history = Request::History {
        before: None,
        limit: 50,
        with: None,
    };
    let history = items(c.ask(history).await.unwrap());
    let hi = Event::ClipText("hi".into());
    assert!(history.iter().any(|item| item.event == hi));

    // Beta learns from alpha where gamma is, and gamma remembers alpha.
    for machine in [&a, &b, &c] {
        machine.until("all three online", all_online(3)).await;
    }
    c.stop().await;
    b.until("gamma offline", |s| !all_online(3)(s)).await;
    c.resume().await;
    for machine in [&a, &b, &c] {
        machine.until("all three online again", all_online(3)).await;
    }
}

/// Only gamma can make the connection, and it learns the members after the
/// greeting.
#[tokio::test(flavor = "multi_thread")]
async fn a_machine_that_restarts_right_after_joining_finds_the_way_back() {
    let a = Machine::start(&Addresses::default()).await;
    a.create("alpha").await;
    let through = a.addresses.lock().unwrap()[0];
    let mut c = Machine::start(&Addresses::default()).await;
    c.join_at(through, "gamma", PASSWORD).await.unwrap();
    c.stop().await;
    c.resume().await;
    c.until("both online", all_online(2)).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stranger_is_told_nothing_about_the_room() {
    use crate::common::raw::{hear, say};
    use murmur_proto::{HostMessage, JoinerMessage};

    let (a, _b) = pair().await;
    let address = a.addresses.lock().unwrap()[0];
    let raw = Raw::stranger(6);
    let peer = raw.endpoint.connect_to_pair(address, None).await.unwrap();
    let (mut send, mut receive) = peer.connection.open_bi().await.unwrap();
    say(&mut send, &JoinerMessage::Describe).await;
    let answer: HostMessage = hear(&mut receive).await.unwrap();
    assert_eq!(answer, HostMessage::Nothing);
}
