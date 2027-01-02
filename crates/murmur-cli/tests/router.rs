//! Messages without an address.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{World, label, refuse, status};
use murmur_proto::{
    Delivery, EntryId, Failure, Reply, Request, RouteAsk, RoutePlace, Routed, Sender, Sent,
};

const TELL: [&str; 2] = ["tell", "the search is slow"];

fn place(room: &str, to: &str, leads: bool) -> RoutePlace {
    RoutePlace {
        room: format!("id-of-{room}"),
        room_name: label(room),
        to: to.parse().unwrap(),
        leads,
        project: (!leads).then(|| "Shop".into()),
    }
}

fn failure() -> Failure {
    let Reply::Failed(failure) = refuse("route.failed") else {
        panic!("no failure");
    };
    failure
}

/// Two places, and who is chosen gets it.
fn router(sure: bool, failure: Option<Failure>) -> impl FnMut(&Request) -> Reply + Send {
    move |request| match request {
        Request::Route(RouteAsk::Find { .. }) => Reply::Routed(Routed {
            places: vec![
                place("shop", "api@laptop", false),
                place("clinic", "lead@desk", true),
            ],
            sure,
            failure: failure.clone(),
        }),
        Request::Route(RouteAsk::Show) => Reply::Router {
            always_ask: true,
            tune: Default::default(),
        },
        Request::Send { to, .. } => Reply::Sent {
            messages: vec![Sent {
                id: EntryId {
                    author: status().machines[0].id,
                    sequence: 1,
                },
                to: to.to_string().parse().unwrap(),
                state: Delivery::Delivered,
            }],
        },
        Request::Status => Reply::Status(status()),
        _ => Reply::Done,
    }
}

/// The room and the address that a message went to.
fn sent(world: &World) -> Option<(String, String)> {
    let changes = world.changes();
    let mut selected = String::new();
    for request in changes {
        match request {
            Request::Select { room } => selected = room,
            Request::Send { from, to, text, .. } => {
                assert_eq!((from, text.as_str()), (Sender::User, TELL[1]));
                return Some((selected, to.to_string()));
            }
            _ => {}
        }
    }
    None
}

#[tokio::test]
async fn a_message_goes_at_once_to_the_room_that_was_found() {
    let mut world = World::new();
    assert_eq!(world.run(&TELL, router(true, None)).await, 0);
    let expected = ("id-of-shop".into(), "api@laptop".into());
    assert_eq!(sent(&world), Some(expected));
    let said = world.err.text() + &world.out.text();
    assert!(said.contains("api@laptop in shop"), "{said}");
}

#[tokio::test]
async fn the_human_chooses_if_murmur_is_not_sure() {
    for failure in [None, Some(failure())] {
        let mut world = World::new();
        world.person(&["2"]);
        assert_eq!(world.run(&TELL, router(false, failure)).await, 0);
        let expected = ("id-of-clinic".into(), "lead@desk".into());
        assert_eq!(sent(&world), Some(expected));
    }
}

#[tokio::test]
async fn nothing_is_sent_if_nobody_can_choose() {
    let mut world = World::new();
    assert_ne!(world.run(&TELL, router(false, None)).await, 0);
    assert_eq!(sent(&world), None);
    let said = world.err.text();
    assert!(said.contains("murmur send"), "{said}");

    let mut world = World::new();
    let line = [TELL[0], TELL[1], "--json"];
    assert_eq!(world.run(&line, router(false, None)).await, 1);
    assert_eq!(world.json()["places"][1]["to"]["agent"], "lead");
    assert_eq!(sent(&world), None);
}

#[tokio::test]
async fn a_dry_run_sends_nothing() {
    let mut world = World::new();
    let line = [TELL[0], TELL[1], "--dry-run"];
    assert_eq!(world.run(&line, router(true, None)).await, 0);
    assert_eq!(sent(&world), None);
    let said = world.out.text();
    assert!(said.contains("api@laptop in shop"), "{said}");
    assert!(!said.contains("lead@desk"), "{said}");
}

#[tokio::test]
async fn an_agent_cannot_write_in_the_name_of_the_human() {
    let mut world = World::new();
    world.env.inside_claude = true;
    assert_ne!(world.run(&TELL, router(true, None)).await, 0);
    assert!(world.changes().is_empty());
}

#[tokio::test]
async fn the_setting_is_shown_and_changed() {
    let mut world = World::new();
    assert_eq!(world.run(&["router"], router(true, None)).await, 0);
    assert!(world.out.text().contains("before it is sent"));
    for (word, always_ask) in [("always", true), ("unsure", false)] {
        let mut world = World::new();
        assert_eq!(world.run(&["router", word], router(true, None)).await, 0);
        let set = Request::Route(RouteAsk::Set { always_ask });
        assert_eq!(world.changes(), [set]);
    }
}
