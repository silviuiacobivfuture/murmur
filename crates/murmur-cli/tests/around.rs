//! People on the net who are in no room with the Human, from the terminal.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use murmur_core::MachineId;
use murmur_proto::{
    AroundAsk, AroundReply, EntryId, KnockInfo, NetAsked, NetPerson, NetRoom, NetState, PeopleAsk,
    PeopleReply, Reply, Request,
};

const KNOCK: EntryId = EntryId {
    author: MachineId([7; 32]),
    sequence: 5,
};

fn shop() -> NetRoom {
    NetRoom {
        id: "07".into(),
        name: label("shop"),
        about: "We sell shoes\u{1b}[31m".into(),
        owner: Some(label("ann")),
    }
}

fn person() -> NetPerson {
    NetPerson {
        name: Some(label("ann")),
        account: Some("ann@example.com".into()),
        address: "100.64.0.9:47800".parse().unwrap(),
        machine: MachineId([9; 32]),
        rooms: vec![shop()],
    }
}

fn asked(state: NetState) -> NetAsked {
    NetAsked {
        id: "a1b2c3d4".into(),
        person: Some(label("ann")),
        room: label("shop"),
        is_agent: false,
        why: "a test".into(),
        millis: None,
        at: NOW,
        state,
        since: NOW,
        answer: String::new(),
    }
}

fn net(state: NetState) -> impl FnMut(&Request) -> Reply + Send + 'static {
    let mut usual = daemon(status(), vec![]);
    move |request| {
        let Request::People(PeopleAsk::Around(ask)) = request else {
            return usual(request);
        };
        Reply::People(PeopleReply::Around(match ask {
            AroundAsk::Look => AroundReply::Found {
                people: vec![person()],
                silent: 2,
            },
            AroundAsk::Mine => AroundReply::Mine {
                name: None,
                shown: Some(false),
                asked: vec![asked(state)],
                knocks: vec![KnockInfo {
                    id: KNOCK,
                    name: label("bo"),
                    source: "bo@example.com".into(),
                    why: "I do the tests".into(),
                    agent_for: None,
                    millis: None,
                    at: NOW,
                }],
                blocked: vec![],
            },
            _ => return Reply::Done,
        }))
    }
}

fn did(world: &World) -> Vec<AroundAsk> {
    let all = world.changes().into_iter();
    let asks = all.filter_map(|request| match request {
        Request::People(PeopleAsk::Around(AroundAsk::Look | AroundAsk::Mine)) => None,
        Request::People(PeopleAsk::Around(ask)) => Some(ask),
        _ => None,
    });
    asks.collect()
}

#[tokio::test]
async fn the_list_names_people_rooms_and_what_others_see_of_me() {
    let mut world = World::new();
    assert_eq!(world.run(&["around"], net(NetState::Waits)).await, 0);
    let shown = world.out.text();
    for text in [
        "ann@example.com",
        "Room shop, owned by ann",
        "We sell shoes",
        "2 other computers show nothing",
        "Others cannot see you",
    ] {
        assert!(shown.contains(text), "{text} in {shown}");
    }
    assert!(!shown.contains("\u{1b}[31m"), "{shown:?}");
}

#[tokio::test]
async fn showing_a_name_says_first_what_others_see() {
    let line = ["around", "find-me", "on", "--as", "bo"];
    let mut world = World::new();
    world.person(&["n"]);
    assert_eq!(world.run(&line, net(NetState::Waits)).await, 4);
    assert_eq!(did(&world), []);
    assert!(world.err.text().contains("They see no agent"));
    let mut world = World::new();
    world.person(&["y"]);
    assert_eq!(world.run(&line, net(NetState::Waits)).await, 0);
    let name = Some(label("bo"));
    assert_eq!(did(&world), [AroundAsk::FindMe { name }]);
}

#[tokio::test]
async fn a_room_is_asked_for_by_its_name() {
    let line = [
        "around", "ask-join", "shop", "--why", "a test", "--as", "bo",
    ];
    let mut world = World::new();
    assert_eq!(world.run(&line, net(NetState::Waits)).await, 0);
    let expected = AroundAsk::AskJoin {
        address: person().address,
        machine: person().machine,
        room: shop(),
        name: label("bo"),
        why: "a test".into(),
    };
    assert_eq!(did(&world), [expected]);
    let line = ["around", "ask-join", "lab", "--why", "a test", "--as", "bo"];
    let mut world = World::new();
    assert_ne!(world.run(&line, net(NetState::Waits)).await, 0);
    assert_eq!(did(&world), []);
}

#[tokio::test]
async fn a_yes_shows_who_it_is_and_asks_first() {
    let line = ["around", "accept", "070707-5"];
    let mut world = World::new();
    world.person(&["n"]);
    assert_eq!(world.run(&line, net(NetState::Waits)).await, 4);
    assert_eq!(did(&world), []);
    let said = world.err.text();
    assert!(said.contains("Nobody checked the name bo"), "{said}");
    assert!(said.contains("bo@example.com"), "{said}");
    let mut world = World::new();
    world.person(&["y"]);
    assert_eq!(world.run(&line, net(NetState::Waits)).await, 0);
    assert_eq!(did(&world), [AroundAsk::Yes { knock: KNOCK }]);
}

#[tokio::test]
async fn each_state_says_what_to_do() {
    for (state, says) in [
        (NetState::Waits, "takes it back"),
        (NetState::Away, "tries again by itself"),
        (NetState::Ready, "murmur around enter a1b2c3d4"),
        (NetState::Refused, "refused"),
        (NetState::Expired, "nobody answered in time"),
        (NetState::Busy, "no more requests"),
        (NetState::NameTaken, "--as <name>"),
        (NetState::Gone, "not offered any more"),
    ] {
        let mut world = World::new();
        assert_eq!(world.run(&["around", "requests"], net(state)).await, 0);
        let shown = world.out.text();
        assert!(shown.contains(says), "{says} in {shown}");
    }
}
