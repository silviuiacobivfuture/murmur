//! Who stands in is in the log, where a machine that somebody took over can write
//! too. So the key goes on only after the Human said so where it is.

use murmur_client::place::Place;
use murmur_proto::{Change, ChangeAsk, ChangeInfo, Request, SharedSecret, Status};

use super::{
    super::keep::{self, What},
    allowed::{answer, human, typed, with_pin},
    common::{Machine, raw::Raw},
    daemons::{ask, asks, connect, has_key, has_problem, pair, plane_of, set_order, until_key},
    engine::on,
    *,
};

fn keys(status: &Status) -> Vec<&ChangeInfo> {
    let all = status.changes.iter();
    all.filter(|info| matches!(info.change, Some(Change::PlaneKey { .. })))
        .collect()
}

/// The entry about this machine, on one that has the key.
pub(super) async fn key_for(machine: &Machine, name: &str) -> ChangeInfo {
    let wanted = Change::PlaneKey {
        machine: name.parse().unwrap(),
    };
    let is_there = |status: &Status| {
        keys(status)
            .iter()
            .any(|info| info.change.as_ref() == Some(&wanted))
    };
    let status = machine.until("it asks about the key", is_there).await;
    let mut all = status.changes.into_iter();
    all.find(|info| info.change.as_ref() == Some(&wanted))
        .unwrap()
}

async fn order(machine: &Machine, names: &[&str]) {
    let order = names.iter().map(|name| name.parse().unwrap()).collect();
    human(machine, Request::SetMainOrder { order })
        .await
        .unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_machine_that_names_itself_gets_no_key_before_the_yes() {
    let fake = plane();
    let (mut a, b, _log) = with_pin().await;
    typed(&a, &fake).await;
    b.until("alpha asks", asks("alpha")).await;
    order(&b, &["beta"]).await;
    let change = key_for(&a, "beta").await;
    // It has no key, so it cannot say who gets it.
    assert!(keys(&b.status().await).is_empty());
    let refused = human(&b, answer(&change)).await.unwrap_err();
    assert_eq!(refused.code, "change.unknown");
    // A program on alpha cannot say it either.
    let refused = a.ask(answer(&change)).await.unwrap_err();
    assert_eq!(refused.failure().code, "control.locked");
    let made_up = ChangeAsk::Ask {
        from: murmur_proto::Sender::User,
        change: change.change.clone().unwrap(),
        why: String::new(),
    };
    let refused = human(&a, Request::Change(made_up)).await.unwrap_err();
    assert_eq!(refused.code, "change.by_hand");

    // It takes the page, and says why tasks wait.
    a.stop().await;
    let status = b.until("tasks wait", has_problem("plane.no_key")).await;
    assert_eq!(plane_of(&status).asker, None);
    assert!(!has_key(&b).await);
    a.resume().await;
    let change = key_for(&a, "beta").await;
    human(&a, answer(&change)).await.unwrap();
    until_key(&b, true).await;
    let is_over = |status: &Status| keys(status).is_empty();
    for machine in [&a, &b] {
        machine.until("nothing waits", is_over).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_no_holds_until_the_human_names_it_where_the_key_is() {
    let fake = plane();
    let (a, b, log) = with_pin().await;
    typed(&a, &fake).await;
    order(&b, &["beta"]).await;
    let change = key_for(&a, "beta").await;
    let no = Request::Change(ChangeAsk::Answer {
        id: change.id,
        allow: false,
        seen: String::new(),
    });
    a.ask(no).await.unwrap();
    a.until("nothing waits", |s| keys(s).is_empty()).await;
    // The order as it was already says nothing about the key.
    order(&a, &["beta"]).await;
    assert!(!has_key(&b).await);
    order(&a, &[]).await;
    order(&a, &["beta"]).await;
    until_key(&b, true).await;
    // Once it is out of the order, another machine cannot bring it back. The yes ends
    // at once, and not when somebody looks at the order.
    let beta = Raw::id_of(&b);
    order(&a, &[]).await;
    let may_have = on(&log, &a, move |engine| {
        keep::read(engine).unwrap().1.may_have(beta)
    });
    assert!(!may_have.await);
    until_key(&b, false).await;
    order(&b, &["beta"]).await;
    key_for(&a, "beta").await;
    assert!(!has_key(&b).await);
}

/// Without a PIN the login shows whose yes it is. An agent has none.
#[tokio::test(flavor = "multi_thread")]
async fn in_a_room_without_a_pin_the_yes_needs_a_login() {
    let fake = plane();
    let (a, b, _log) = pair().await;
    ask(&a, connect(&fake)).await.unwrap();
    b.until("alpha asks", asks("alpha")).await;
    set_order(&b, &["beta"]).await;
    let change = key_for(&a, "beta").await;
    assert_eq!(change.blocked, None);
    let human = a.place.lock().unwrap().clone();
    for (place, code) in [
        (Place::Agent, "login.agent"),
        (Place::Nowhere, "login.needed"),
        (Place::Terminal("another".into()), "login.needed"),
    ] {
        *a.place.lock().unwrap() = place;
        let mut client = a.client().await;
        let refused = client.request(&answer(&change)).await.unwrap_err();
        assert_eq!(refused.failure().code, code);
    }
    assert!(!has_key(&b).await);
    *a.place.lock().unwrap() = human;
    a.ask(answer(&change)).await.unwrap();
    until_key(&b, true).await;
}

/// It gives out a key of its own and says who may have that. This ends with it.
#[tokio::test(flavor = "multi_thread")]
async fn whoever_sends_a_false_key_chooses_nobody_for_the_next() {
    let fake = plane();
    let (a, b, log) = with_pin().await;
    typed(&a, &fake).await;
    order(&b, &["beta"]).await;
    key_for(&a, "beta").await;
    let beta = Raw::id_of(&b);
    // The very stamp of the key, but another key. Then a later stamp.
    let lied = on(&log, &a, move |engine| {
        let (changed, kept) = keep::read(engine).unwrap();
        let mut key = kept.what.key().unwrap().clone();
        key.key = Secret("false".into());
        let lie = |changed| SharedSecret {
            changed,
            plane: Some(key.clone()),
            off: false,
            refresh: None,
            granted: vec![beta],
        };
        [changed, changed + 1].map(|changed| {
            keep::take(engine, beta, &lie(changed)).unwrap();
            keep::read(engine).unwrap().1.may_have(beta)
        })
    })
    .await;
    assert_eq!(lied, [false, true]);
    typed(&a, &fake).await;
    let may_have = on(&log, &a, move |engine| {
        let (_, kept) = keep::read(engine).unwrap();
        assert!(matches!(kept.what, What::Here(_)));
        kept.may_have(beta)
    });
    assert!(!may_have.await);
}
