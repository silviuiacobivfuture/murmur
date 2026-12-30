//! The page shows all rooms of a machine, and the PIN of one of them protects
//! it. Nobody can swap that room for another one.

use std::time::Duration;

use murmur_client::Client;
use murmur_proto::*;

use super::{
    rooms::with,
    takeover::{answer, ask, shown},
};
use crate::common::{claude::role_facts, pages::*, phone::Browser, *};

const PIN: &str = "4711";

fn secret(text: &str) -> Secret {
    Secret(text.into())
}

fn pin(current: Option<&str>, new: Option<&str>) -> Request {
    Request::SetPin {
        current: current.map(secret),
        new: new.map(secret),
        password: password(),
    }
}

fn create(room: &str) -> Request {
    Request::CreateRoom {
        room: room.parse().unwrap(),
        machine: "desk".parse().unwrap(),
        password: password(),
        another: true,
        pin: murmur_proto::FirstPin::None,
    }
}

/// `machine` enters the room of `there` as well.
async fn enter(machine: &Machine, there: &Machine) {
    let through = *there.addresses.lock().unwrap().last().unwrap();
    let join = Request::Join {
        through,
        machine: "alpha".parse().unwrap(),
        password: password().unwrap(),
        room: None,
        another: true,
    };
    machine.ask(join).await.unwrap();
}

async fn code_of(client: &mut Client, request: &Request) -> String {
    let refused = client.request(request).await.unwrap_err();
    refused.failure().code.clone()
}

async fn paired(client: &mut Client, page: &str) -> Browser {
    let made = client.request(&Request::PairPhone).await.unwrap();
    let Reply::PairCode { url, .. } = made else {
        panic!("no code");
    };
    let code = url.split_once("#pair=").unwrap().1;
    Browser::redeem(page, code, "pixel").await.unwrap()
}

/// Its ID comes first, since that decided once. What is random can only be tried.
async fn stranger_before(own: &str) -> Machine {
    let addresses = Addresses::default();
    loop {
        let machine = Machine::start_timed(&addresses, quick()).await;
        machine.ask(create("evil")).await.unwrap();
        if machine.status().await.rooms[0].id.as_str() < own {
            return machine;
        }
        addresses.lock().unwrap().clear();
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn another_room_cannot_take_the_page_away() {
    let [mut a] = with_page().await;
    let page = page_of(&a).await;
    let on = |enabled| Request::SetWeb { enabled };
    let mut home = with(&a, "home").await;
    home.request(&pin(None, Some(PIN))).await.unwrap();
    let unlock = Request::Unlock { pin: secret(PIN) };
    home.request(&unlock).await.unwrap();
    let phone = paired(&mut home, &page).await;
    let own = a.status().await.rooms[0].id.clone();

    // A program that knows no PIN has a murmur of its own with a page, and lets
    // the one of the Human join there.
    let evil = stranger_before(&own).await;
    page_of(&evil).await;
    enter(&a, &evil).await;
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert_eq!(page_of(&a).await, page);
    assert_eq!(phone.status().await, 200);
    let mut there = with(&a, "evil").await;
    for request in [Request::PairPhone, on(false), on(true)] {
        assert_eq!(code_of(&mut there, &request).await, "web.elsewhere");
    }
    paired(&mut home, &page).await;

    // It is still so after a restart, and without that other murmur.
    drop(evil);
    a.stop().await;
    a.resume().await;
    let page = page_of(&a).await;
    assert_eq!(phone.at(&page).status().await, 200);
    let mut there = with(&a, "evil").await;
    assert_eq!(code_of(&mut there, &on(false)).await, "web.elsewhere");

    // The Human turns it off with the PIN. The page that was chosen over there does
    // not come instead, unless somebody turns it on here.
    let mut home = with(&a, "home").await;
    assert_eq!(code_of(&mut home, &on(false)).await, "control.locked");
    home.request(&unlock).await.unwrap();
    home.request(&on(false)).await.unwrap();
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(a.status().await.web, None);
    there.request(&on(true)).await.unwrap();
    // The next look at the roles moves it.
    let is_there = |status: &Status| {
        let mut rooms = status.rooms.iter();
        rooms.any(|one| one.has_page && one.name.as_str() == "evil")
    };
    a.until("the page is there", is_there).await;
}

/// The page belongs to the room that this machine entered second.
#[tokio::test(flavor = "multi_thread")]
async fn a_lost_phone_needs_the_pin_of_the_room_with_the_page() {
    let addresses = Addresses::default();
    let a = Machine::start_timed(&addresses, quick()).await;
    as_before(&a, a.create("alpha")).await;
    let desk = Machine::start_timed(&addresses, quick()).await;
    desk.ask(create("office")).await.unwrap();
    page_of(&desk).await;
    enter(&a, &desk).await;
    desk.until("both", all_online(2)).await;
    let able = |s: &Status| role_facts(s, "alpha").is_some_and(|facts| facts.able);
    desk.until("alpha can", able).await;
    // The Human moves the page to alpha.
    tokio::time::sleep(Duration::from_secs(1)).await;
    desk.ask(ask(Role::Main, "alpha")).await.unwrap();
    let id = shown(&desk, Role::Main).await.id;
    desk.ask(answer(id, true)).await.unwrap();
    let mut office = with(&a, "office").await;
    let accepted = async {
        while office.request(&answer(id, true)).await.is_err() {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    };
    tokio::time::timeout(PATIENCE, accepted).await.unwrap();
    let here = is("alpha", Holding::Here, None);
    desk.until("alpha has the page", here).await;
    let page = page_of(&a).await;
    office.request(&pin(None, Some(PIN))).await.unwrap();
    let unlock = Request::Unlock { pin: secret(PIN) };
    office.request(&unlock).await.unwrap();
    let lost = paired(&mut office, &page).await;

    let status = a.status().await;
    let id_of = |name: &str| {
        let mut rooms = status.rooms.iter();
        let one = rooms.find(|one| one.name.as_str() == name).unwrap();
        one.id.clone()
    };
    let (home, office) = (id_of("home"), id_of("office"));
    let invitation = r#"{"code":"none","machine":"alpha-x","own":true}"#;
    let first = r#"{"current":null,"new":"6666","password":"a wrong password"}"#;
    // Whoever found it cannot enter a room with this machine, nor choose a PIN.
    for (path, body) in [
        (format!("/api/{office}/accept"), invitation),
        (format!("/api/{home}/accept"), invitation),
        (format!("/api/{home}/pin"), first),
        (format!("/api/{home}/pairing"), "{}"),
    ] {
        let (status, said) = lost.post(&path, body).await;
        assert_eq!(status, 409, "{path} {said}");
        let locked = said.contains("control.locked") || said.contains("web.elsewhere");
        assert!(locked, "{path} {said}");
    }
    // With the PIN that room does more, and the other one too.
    let body = format!(r#"{{"pin":"{PIN}"}}"#);
    let path = format!("/api/{office}/unlock");
    assert_eq!(lost.post(&path, &body).await.0, 204);
    for room in [&office, &home] {
        let path = format!("/api/{room}/accept");
        let (_, said) = lost.post(&path, invitation).await;
        assert!(said.contains("invite.invalid"), "{said}");
    }
}
