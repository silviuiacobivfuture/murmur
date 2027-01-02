//! A room that was connected with 0.8, where each room had a key of its own, on some of
//! its machines. It goes on by itself.

use std::sync::{Arc, Mutex};

use murmur_engine::Engine;
use murmur_proto::{Change, PlaneAsk};

use super::{
    super::old::{self, OLD, OldKept, OldWhat},
    common::{Machine, raw},
    daemons::{ask, connect, has_problem, pair, plane_of, until_key},
    engine::{on, yes},
    log::Log,
    *,
};

/// As 0.8 wrote it into the log, without an account.
async fn allowed(log: &Arc<Mutex<Log>>, machine: &Machine, fake: &Fake) {
    let address = fake.address.clone();
    on(log, machine, move |engine| {
        let change = Change::Plane {
            address,
            workspace: "team".into(),
            account: None,
        };
        yes(engine, change);
    })
    .await;
}

/// What a machine had that is off now.
fn had(machine: &Machine, stamp: u64, what: OldWhat) {
    let kept = OldKept {
        what,
        holders: vec![(raw::Raw::id_of(machine), "alpha".into())],
    };
    let text = serde_json::to_string(&kept).unwrap();
    raw::set(machine, OLD, &(stamp, text));
}

fn is_clean(engine: &Engine) -> bool {
    let kept = crate::shared::load::<String>(engine, OLD).unwrap();
    kept.is_some_and(|(_, text)| text == serde_json::to_string(&OldKept::default()).unwrap())
}

fn is_well(status: &murmur_proto::Status) -> bool {
    let plane = status.plane.as_ref();
    plane.is_some_and(|plane| plane.at.is_some() && plane.problem.is_none())
}

#[tokio::test(flavor = "multi_thread")]
async fn the_key_moves_over_once_its_machine_is_on() {
    let fake = plane();
    let (mut a, b, log) = pair().await;
    allowed(&log, &a, &fake).await;
    // Until then the screens say what is missing, and what to do.
    let status = b.until("no key", has_problem("plane.key_away")).await;
    assert_eq!(plane_of(&status).connection, None);
    a.stop().await;
    had(&a, 1_000, OldWhat::Here(key(&fake)));
    a.resume().await;
    for machine in [&a, &b] {
        until_key(machine, true).await;
        let status = machine.until("it goes on", is_well).await;
        let (_, name) = plane_of(&status).connection.unwrap();
        assert_eq!(name.as_str(), "team");
    }
    assert!(on(&log, &a, |engine| is_clean(engine)).await);
    // Nobody had to say yes to anything.
    assert!(a.status().await.changes.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn typing_the_key_once_is_enough_if_its_machine_stays_off() {
    let fake = plane();
    let (a, b, log) = pair().await;
    allowed(&log, &a, &fake).await;
    b.until("no key", has_problem("plane.key_away")).await;
    ask(&b, connect(&fake)).await.unwrap();
    for machine in [&a, &b] {
        machine.until("it goes on", is_well).await;
    }
}

/// It was off while the room was disconnected, and comes back with the key.
#[tokio::test(flavor = "multi_thread")]
async fn a_room_that_was_disconnected_stays_so() {
    let fake = plane();
    let (mut a, mut b, log) = pair().await;
    allowed(&log, &a, &fake).await;
    b.stop().await;
    had(&b, 2_000, OldWhat::Off);
    b.resume().await;
    for machine in [&a, &b] {
        machine.until("disconnected", |s| s.plane.is_none()).await;
    }
    a.stop().await;
    had(&a, 1_000, OldWhat::Here(key(&fake)));
    a.resume().await;
    // What it had is looked at when it starts, and told at once.
    tokio::time::sleep(Duration::from_secs(3)).await;
    for machine in [&a, &b] {
        assert!(machine.status().await.plane.is_none());
        let none = ask(machine, PlaneAsk::Accounts).await.unwrap();
        let empty = murmur_proto::Reply::PlaneAccounts { accounts: vec![] };
        assert_eq!(none, empty);
    }
    assert!(fake.seen().is_empty());
}

/// What is stored can always be read, also by the one that wrote it.
#[test]
fn what_0_8_stored_can_be_read() {
    let text = r#"{"what":{"Here":{"address":"https://plane.example.com","workspace":"team","key":"secret"}},"holders":[],"granted":[],"told":0}"#;
    let kept: OldKept = serde_json::from_str(text).unwrap();
    assert!(matches!(kept.what, OldWhat::Here(key) if key.workspace == "team"));
    let kept: OldKept = serde_json::from_str(r#"{"what":"Off"}"#).unwrap();
    assert_eq!(kept.what, OldWhat::Off);
    for (workspace, name) in [("Shop_One", "shop-one"), ("--", "plane"), ("ü", "plane")] {
        assert_eq!(old::usual_name(workspace).unwrap().as_str(), name);
    }
}
