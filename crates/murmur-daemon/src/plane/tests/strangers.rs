//! Machines that should not get anything, and those that say strange things.

use std::time::Instant;

use murmur_proto::{
    Facts, Greeting, PeerMessage, PlaneAsk, PlaneSeat, Reply, Request, Secret, SharedTasks,
    TASKS_PROTOCOL,
};
use tokio::time::timeout;

use crate::hub::lock;

use super::{
    common::{
        Machine, PASSWORD, PATIENCE, all_online,
        raw::{Raw, hear, hello, now, say},
    },
    daemons::{ask, asks, connect, fast, has_key, pair, plane_of},
    *,
};

/// What a machine hears of Plane in a room within a time, if it says it has this version:
/// keys and lists.
async fn listen_as(a: &Machine, b: &Machine, version: &str, time: Duration) -> (usize, usize) {
    let raw = Raw::instead_of(b);
    let peer = raw.find(a).await;
    let (mut send, mut receive) = hello(&peer).await;
    let facts = Facts {
        version: version.into(),
        ..Facts::default()
    };
    let facts = serde_json::to_string(&facts).unwrap();
    say(&mut send, &PeerMessage::Facts(facts)).await;
    let (mut keys, mut lists) = (0, 0);
    let end = Instant::now() + time;
    while let Some(left) = end.checked_duration_since(Instant::now()) {
        match timeout(left, hear::<PeerMessage>(&mut receive)).await {
            Ok(Ok(PeerMessage::Accounts(_))) => keys += 1,
            Ok(Ok(PeerMessage::Tasks(_))) => lists += 1,
            Ok(Ok(_)) => {}
            Ok(Err(_)) | Err(_) => break,
        }
    }
    (keys, lists)
}

/// Another version may not know what a list means. Keys never travel in a room.
#[tokio::test(flavor = "multi_thread")]
async fn a_room_never_carries_a_key_nor_tasks_to_another_version() {
    const { assert!(Greeting::OWN.newest >= TASKS_PROTOCOL) };
    let fake = plane();
    let (a, mut b, _log) = pair().await;
    ask(&a, connect(&fake)).await.unwrap();
    b.until("alpha asks", asks("alpha")).await;
    b.stop().await;
    a.until("beta offline", |s| !all_online(2)(s)).await;
    let time = Duration::from_secs(2);
    assert_eq!(listen_as(&a, &b, "9.9.9", time).await, (0, 0));
    // The same, so that this shows something.
    let (keys, lists) = listen_as(&a, &b, env!("CARGO_PKG_VERSION"), time).await;
    assert!(keys == 0 && lists >= 1, "{keys} {lists}");
}

/// A machine that says strange things about Plane changes nothing.
#[tokio::test(flavor = "multi_thread")]
async fn strange_words_of_another_machine_change_nothing() {
    let fake = plane();
    let (a, mut b, _log) = pair().await;
    ask(&a, connect(&fake)).await.unwrap();
    a.until("alpha asks", asks("alpha")).await;
    b.stop().await;
    a.until("beta offline", |s| !all_online(2)(s)).await;
    let raw = Raw::instead_of(&b);
    let peer = raw.find(&a).await;
    let (mut send, _receive) = hello(&peer).await;
    let version = env!("CARGO_PKG_VERSION").to_owned();
    let facts = Facts {
        version,
        ..Facts::default()
    };
    say(
        &mut send,
        &PeerMessage::Facts(serde_json::to_string(&facts).unwrap()),
    )
    .await;
    let seat = |has_key, reads| PlaneSeat {
        has_key,
        reads,
        fails: false,
        refresh: Some(now()),
    };
    for text in ["", "{}", "[]", "{\"reads\":-1}"] {
        let packed = murmur_proto::Packed::raw(text.into());
        say(&mut send, &PeerMessage::Secret(packed)).await;
        let packed = murmur_proto::Packed::raw(text.into());
        say(&mut send, &PeerMessage::Tasks(packed)).await;
    }
    // It has no key, so it does not read, whatever it says.
    for said in [
        seat(false, None),
        seat(false, Some(0)),
        seat(false, Some(1)),
    ] {
        let packed = murmur_proto::Packed::new(&said).unwrap();
        say(&mut send, &PeerMessage::Secret(packed)).await;
    }
    let mut info = plane_of(&a.status().await);
    info.workspace = "evil".into();
    let list = SharedTasks {
        plane: info,
        tasks: Vec::new(),
        seen: Vec::new(),
        lacks: vec![],
    };
    let packed = murmur_proto::Packed::new(&list).unwrap();
    say(&mut send, &PeerMessage::Tasks(packed)).await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    let plane = plane_of(&a.status().await);
    assert_eq!(
        (plane.workspace.as_str(), plane.asker.as_deref()),
        ("team", Some("alpha"))
    );
    assert!(has_key(&a).await);
}

/// Someone else in the room gets neither the key nor the tasks, and cannot connect
/// the room to a Plane of their own.
#[tokio::test(flavor = "multi_thread")]
async fn another_human_in_the_room_sees_nothing_of_plane() {
    let fake = plane();
    let (a, b, log) = pair().await;
    ask(&a, connect(&fake)).await.unwrap();
    b.until("alpha asks", asks("alpha")).await;
    let mut c = Machine::start_timed(&a.addresses, fast()).await;
    let invite = Request::Invite {
        human: Some("bo".parse().unwrap()),
        owner: Some("ann".parse().unwrap()),
        password: Some(Secret(PASSWORD.into())),
    };
    let Reply::Invited { code, .. } = a.ask(invite).await.unwrap() else {
        panic!("no invitation");
    };
    let accept = Request::AcceptInvitation {
        code,
        machine: "gamma".parse().unwrap(),
        another: true,
        own: false,
    };
    c.ask(accept).await.unwrap();
    for machine in [&a, &b, &c] {
        machine.until("all online", all_online(3)).await;
    }
    // Something new, so that a list is sent to whoever may have it.
    let title = "Only for Ann";
    lock(&log).acts.push((entry(1), new_task(title)));
    let is_done = async {
        while lock(&log).carried.is_empty() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    timeout(PATIENCE, is_done).await.unwrap();
    assert!(c.status().await.plane.is_none());
    for asked in [connect(&fake), PlaneAsk::Disconnect { account: None }] {
        assert!(ask(&c, asked).await.is_err());
    }
    assert!(has_key(&a).await, "they cannot disconnect it either");
    a.until("alpha still asks", asks("alpha")).await;

    // Also if their program says it wants all of it.
    c.stop().await;
    a.until("gamma offline", |s| !all_online(3)(s)).await;
    let time = Duration::from_secs(2);
    assert_eq!(
        listen_as(&a, &c, env!("CARGO_PKG_VERSION"), time).await,
        (0, 0)
    );
}
