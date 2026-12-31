//! How the first main machine is found: after an update, with other Humans, and
//! with several rooms.

use std::time::Duration;

use murmur_client::Client;
use murmur_proto::{Greeting, Holding, Reply, Request, Secret, Status, WORK_PROTOCOL};

use crate::common::{
    pages::*,
    raw::{Raw, hello_as, say_old_facts},
    *,
};

/// The first machine of a new room has the page at once, and still lets nobody
/// in who was not paired.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_room_has_a_page_from_the_start() {
    let addresses = Addresses::default();
    let a = Machine::start_timed(&addresses, quick()).await;
    assert_eq!(a.status().await.web, None, "not before there is a room");
    a.create("alpha").await;
    // Setup tells it right after this.
    let status = a.status().await;
    let page = host(&status.web.unwrap());
    let main = status.roles.main.unwrap();
    assert_eq!((main.machine.as_str(), main.is_chosen), ("alpha", true));
    let refused = open(&page, "/api/status").await.unwrap();
    assert!(refused.starts_with("HTTP/1.1 401"), "{refused}");
    // The next one that joins adds nothing.
    let b = Machine::start_timed(&addresses, quick()).await;
    b.join("beta", PASSWORD).await.unwrap();
    b.until("alpha is main", is("alpha", Holding::Here, None))
        .await;
    assert_eq!(b.status().await.web, None);
}

/// Whoever turned it off keeps it off, on every machine and in every room.
#[tokio::test(flavor = "multi_thread")]
async fn a_page_that_was_turned_off_never_comes_back_by_itself() {
    let [mut a, b] = with_page().await;
    turn(&b, false).await;
    a.until("it is off", |s| s.web.is_none()).await;
    a.stop().await;
    a.resume().await;
    for machine in [&a, &b] {
        machine.ask(Request::Leave).await.unwrap();
        machine.until_left().await;
    }
    for (machine, name) in [(&a, "alpha"), (&b, "beta")] {
        machine.create(name).await;
        tokio::time::sleep(Duration::from_secs(1)).await;
        let status = machine.status().await;
        assert_eq!((status.web, status.roles.page_url), (None, None));
    }
    // Only the Human can change that, and then it is so in the next one too.
    turn(&a, true).await;
    page_of(&a).await;
    a.ask(Request::Leave).await.unwrap();
    a.until_left().await;
    a.create("alpha").await;
    page_of(&a).await;
}

/// The page would show the other room as well, whose PIN protects it.
#[tokio::test(flavor = "multi_thread")]
async fn a_second_room_turns_no_page_on() {
    let [a, _b] = old_machines().await;
    let another = Request::CreateRoom {
        room: "office".parse().unwrap(),
        machine: "alpha".parse().unwrap(),
        password: Some(Secret(crate::common::PASSWORD.into())),
        another: true,
        pin: murmur_proto::FirstPin::None,
    };
    a.ask(another).await.unwrap();
    tokio::time::sleep(Duration::from_secs(1)).await;
    let status = a.status().await;
    assert_eq!((status.rooms.len(), status.web), (2, None));
}

/// Nobody asked for a page, so there is none, whatever happens.
#[tokio::test(flavor = "multi_thread")]
async fn no_page_appears_where_nobody_wanted_one() {
    let [mut a, b] = old_machines().await;
    let known = is("alpha", Holding::Here, None);
    let status = b.until("the founder is main", known).await;
    assert!(!status.roles.main.unwrap().is_chosen);
    a.stop().await;
    tokio::time::sleep(Duration::from_secs(5)).await;
    let status = b.status().await;
    assert_eq!((status.web, status.roles.page_url), (None, None));
    let main = status.roles.main.unwrap();
    assert_eq!((main.state, main.standing_in), (Holding::Missing, None));
}

/// As an older version leaves it: the page is on, and nobody chose a machine.
async fn update_from_old(machine: &mut Machine, phones: &[&str]) {
    machine.stop().await;
    let data = machine.folder.path().join("data");
    std::fs::write(data.join("page.json"), "true").unwrap();
    let phone = |name: &&str| {
        let hash = vec![name.len() as u8; 32];
        serde_json::json!({ "name": name, "token_hash": hash, "paired": 1 })
    };
    let phones: Vec<_> = phones.iter().map(phone).collect();
    std::fs::write(
        data.join("phones.json"),
        serde_json::to_vec(&phones).unwrap(),
    )
    .unwrap();
    machine.resume().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_update_keeps_the_page_where_it_is_on() {
    let [a, mut b] = old_machines().await;
    update_from_old(&mut b, &["pixel"]).await;
    // At once, and not only when it is clear who is the main machine.
    page_of(&b).await;
    let chosen = |s: &Status| s.roles.main.as_ref().is_some_and(|main| main.is_chosen);
    for machine in [&a, &b] {
        let status = machine.until("beta is noted", chosen).await;
        assert_eq!(main(&status).0, "beta", "alpha founded the room");
    }
    assert_eq!(a.status().await.web, None);
    assert_eq!(b.status().await.phones.len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn of_several_pages_the_one_with_phones_stays_after_an_update() {
    let [mut a, mut b] = old_machines().await;
    a.stop().await;
    update_from_old(&mut b, &["pixel"]).await;
    let second = page_of(&b).await;
    a.resume().await;
    update_from_old(&mut a, &[]).await;
    let first = page_of(&a).await;
    let beta = is("beta", Holding::Here, None);
    a.until("beta is main", &beta).await;
    a.until("one page", |s| s.web.is_none()).await;
    until_signpost(&first, "beta").await;
    assert_eq!(page_of(&b).await, second);
    // A restart does not bring the old page back.
    a.stop().await;
    a.resume().await;
    a.until("beta is main", &beta).await;
    a.until("no page here", |s| s.web.is_none()).await;
}

/// It may have a page with phones of which it cannot tell.
#[tokio::test(flavor = "multi_thread")]
async fn with_an_old_version_around_every_page_stays() {
    let [mut a, mut b] = old_machines().await;
    a.stop().await;
    let raw = Raw::instead_of(&a);
    update_from_old(&mut b, &["pixel"]).await;
    let address = b.addresses.lock().unwrap().last().copied().unwrap();
    let peer = raw.connect(&b, address).await;
    let newest = WORK_PROTOCOL - 1;
    let (mut send, _receive) = hello_as(&peer, Greeting { oldest: 1, newest }).await;
    // It says what it does, and nothing about roles.
    say_old_facts(&mut send).await;
    b.until("both online", all_online(2)).await;
    tokio::time::sleep(Duration::from_secs(5)).await;
    let status = b.status().await;
    assert!(status.web.is_some());
    assert!(!status.roles.main.unwrap().is_chosen);
    assert!(status.roles.order.is_empty(), "an old one cannot stand in");
    // Once it is chosen, the old version changes nothing.
    turn(&b, true).await;
    let main = b.status().await.roles.main.unwrap();
    assert_eq!((main.machine.as_str(), main.is_chosen), ("beta", true));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_page_of_a_guest_is_their_own() {
    let (a, b, c) = super::humans::office().await;
    turn(&a, true).await;
    b.until("the page is known", |s| s.roles.page_url.is_some())
        .await;
    let status = c.until("it has looked", |s| s.roles.main.is_some()).await;
    let main = status.roles.main.unwrap();
    assert_eq!((main.machine.as_str(), main.is_chosen), ("gamma", false));
    assert_eq!((status.roles.page_url, status.roles.lead_on), (None, None));
    let order = vec!["alpha".parse().unwrap()];
    let refused = c.code(Request::SetMainOrder { order }).await;
    assert_eq!(refused, "role.not_yours");
    turn(&c, true).await;
    page_of(&c).await;
    let status = a.status().await;
    assert_eq!(status.roles.main.unwrap().machine.as_str(), "alpha");
    assert_eq!(status.roles.order.len(), 1, "not the guest's machine");
}

/// One page for all of them, in the room where it was turned on.
#[tokio::test(flavor = "multi_thread")]
async fn two_rooms_have_one_page() {
    let [mut a, b] = with_page().await;
    let another = Request::CreateRoom {
        room: "office".parse().unwrap(),
        machine: "beta".parse().unwrap(),
        password: Some(Secret(crate::common::PASSWORD.into())),
        another: true,
        pin: murmur_proto::FirstPin::None,
    };
    b.ask(another).await.unwrap();
    let mut office: Client = b.client().await;
    let room = "office".into();
    office.request(&Request::Select { room }).await.unwrap();
    let seen = async |office: &mut Client| match office.request(&Request::Status).await {
        Ok(Reply::Status(status)) => status,
        other => panic!("unexpected {other:?}"),
    };
    let status = seen(&mut office).await;
    assert_eq!(status.roles.main.unwrap().machine.as_str(), "alpha");
    let home = status.roles.lead_on;
    assert!(home.is_none_or(|home| home.machine.as_str() == "beta"));
    // Turning it on there is about the same page.
    let on = Request::SetWeb { enabled: true };
    office.request(&on).await.unwrap();
    assert_eq!(b.status().await.web, None);
    a.stop().await;
    page_of(&b).await;
    // Screens learn it a moment after the page is there.
    b.until("it stands in", |s| main(s).2.is_some()).await;
    let status = seen(&mut office).await;
    let main = status.roles.main.unwrap();
    assert_eq!(main.standing_in.unwrap().as_str(), "beta");
    assert_eq!(status.roles.lead_on.unwrap().machine.as_str(), "beta");
}

/// The phone was paired in the room that `beta` was in first. The page is in
/// the other one now, and the phone is known there as well.
#[tokio::test(flavor = "multi_thread")]
async fn phones_follow_the_page_into_another_room() {
    let addresses = Addresses::default();
    let b = Machine::start_timed(&addresses, quick()).await;
    let first = Request::CreateRoom {
        room: "office".parse().unwrap(),
        machine: "beta".parse().unwrap(),
        password: Some(Secret(crate::common::PASSWORD.into())),
        another: false,
        pin: murmur_proto::FirstPin::None,
    };
    as_before(&b, async {
        b.ask(first).await.unwrap();
    })
    .await;
    let a = Machine::start_timed(&addresses, quick()).await;
    let through = addresses.lock().unwrap().last().copied().unwrap();
    a.create("alpha").await;
    turn(&a, true).await;
    let mut b = b;
    update_from_old(&mut b, &["pixel"]).await;
    page_of(&b).await;
    let join = Request::Join {
        through,
        machine: "beta".parse().unwrap(),
        password: Secret(PASSWORD.into()),
        room: None,
        another: true,
    };
    b.ask(join).await.unwrap();
    let status = b
        .until("alpha has the page", is("alpha", Holding::Here, None))
        .await;
    assert_eq!(status.rooms.len(), 2);
    let status = b.until("no page here", |s| s.web.is_none()).await;
    assert_eq!(status.phones.len(), 1);
    let own = facts(&b, "beta").await;
    assert_eq!((own.phones, own.serving), (1, false));
}
