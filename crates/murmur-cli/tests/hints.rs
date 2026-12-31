//! What helps a person on: the name they meant, and what really happened.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use murmur_proto::{Delivery, EntryId, FoundRoom, Reply, Request, Sent, Status};

const ID: EntryId = EntryId {
    author: DESK,
    sequence: 9,
};

fn online() -> Status {
    let mut state = status();
    state.machines[1].online = true;
    state
}

/// A daemon that queues a message and has the state `later` for it afterwards.
fn sending(state: Status, later: Delivery) -> impl FnMut(&Request) -> Reply + Send {
    move |request| match request {
        Request::Send { .. } => Reply::Sent {
            messages: vec![Sent {
                id: ID,
                to: "reviewer@laptop".parse().unwrap(),
                state: Delivery::Queued,
            }],
        },
        Request::History { .. } => {
            let mut item = message(9, "hi");
            (item.id, item.state) = (ID, Some(later));
            Reply::Items { items: vec![item] }
        }
        _ => Reply::Status(state.clone()),
    }
}

const SEND: [&str; 3] = ["send", "reviewer@laptop", "hi"];

#[tokio::test]
async fn sending_says_what_happened_and_not_only_that_it_was_queued() {
    let mut world = World::new();
    assert_eq!(
        world
            .run(&SEND, sending(online(), Delivery::Delivered))
            .await,
        0
    );
    let text = world.out.text();
    assert!(text.starts_with("✓ delivered"), "{text}");

    let mut world = World::new();
    assert_eq!(
        world
            .run(&SEND, sending(online(), Delivery::Rejected))
            .await,
        1
    );
    assert!(world.out.text().contains("policy blocks"));
}

#[tokio::test]
async fn an_offline_machine_is_named_without_waiting_for_it() {
    let mut world = World::new();
    assert_eq!(
        world.run(&SEND, sending(status(), Delivery::Queued)).await,
        0
    );
    let text = world.out.text();
    assert!(
        text.contains("laptop is offline, and gets it when it is back"),
        "{text}"
    );
    let requests = world.requests.lock().unwrap();
    assert!(
        !requests
            .iter()
            .any(|r| matches!(r, Request::History { .. }))
    );
}

#[tokio::test]
async fn a_wrong_name_is_answered_with_the_right_one() {
    let unknown = |what: &'static str, message: &'static str| {
        move |request: &Request| match request {
            Request::Status => Reply::Status(status()),
            _ => Reply::Failed(murmur_proto::Failure {
                code: what.into(),
                message: message.into(),
                why: "a reason".into(),
                fix: "run something".into(),
            }),
        }
    };
    let agent = "there is no agent reviewr@laptop";
    let machine = "there is no machine named lapto";
    for (line, code, message, meant) in [
        (&["send", "reviewer", "hi"][..], "", "", "`reviewer@laptop`"),
        (&["send", "reviwer", "hi"], "", "", "`reviewer@laptop`"),
        (
            &["send", "reviewr@laptop", "hi"],
            "agent.unknown",
            agent,
            "`reviewer@laptop`",
        ),
        (
            &["machines", "rename", "lapto", "x"],
            "machine.unknown",
            machine,
            "`laptop`",
        ),
        (&["statsu"], "", "", "`status`"),
    ] {
        let mut world = World::new();
        assert_ne!(world.run(line, unknown(code, message)).await, 0);
        let shown = world.err.text();
        assert!(
            shown.contains(&format!("did you mean {meant}?")),
            "{line:?}: {shown}"
        );
    }
    // A new name is checked before anything is asked, with one that would do.
    let mut world = World::new();
    let line = ["machines", "rename", "laptop", "My Box"];
    assert_ne!(world.run(&line, unknown("", "")).await, 0);
    let shown = world.err.text();
    assert!(
        shown.contains("name.character") && shown.contains("such as my-box"),
        "{shown}"
    );
    let mut world = World::new();
    world
        .run(&["send", "stranger", "hi"], unknown("", ""))
        .await;
    assert!(!world.err.text().contains("did you mean"));
}

fn joining(request: &Request) -> Reply {
    match request {
        Request::Status => Reply::Status(empty()),
        Request::FindRooms => Reply::Rooms {
            rooms: vec![FoundRoom {
                id: [1; 16],
                name: label("home"),
                machine: label("laptop"),
                address: "100.64.0.2:1".parse().unwrap(),
            }],
            silent: vec![],
        },
        _ => Reply::Done,
    }
}

#[tokio::test]
async fn a_name_in_use_is_refused_before_the_password_is_asked() {
    let mut world = World::new();
    world.person(&["laptop", "desk", "long password"]);
    world.run(&["join"], joining).await;
    assert!(world.err.text().contains("already called laptop"));
    assert_eq!(world.changes().len(), 1);
    assert!(matches!(&world.changes()[0],
        Request::Join { machine, .. } if machine.as_str() == "desk"));
}

#[tokio::test]
async fn a_missing_room_says_which_machines_were_asked() {
    let nothing = |request: &Request| match request {
        Request::FindRooms => Reply::Rooms {
            rooms: vec![],
            silent: vec![],
        },
        Request::Status => Reply::Status(empty()),
        _ => Reply::Done,
    };
    let mut world = World::new();
    assert_eq!(world.run(&["join"], nothing).await, 1);
    let shown = world.err.text();
    assert!(
        shown.contains("no other machine of yours is online"),
        "{shown}"
    );

    let peer = r#""Peer":{"a":{"HostName":"tower","OS":"linux","UserID":1,
        "TailscaleIPs":["100.64.0.2"],"Online":true}}"#;
    let mut world = World::new();
    let state = CONNECTED.replace(r#""Peer":null"#, peer);
    let program = tailscale(world.folder.path(), &state);
    world.env.tailnet = murmur_tailnet::Client::with_program(program);
    assert_eq!(world.run(&["join"], nothing).await, 1);
    let shown = world.err.text();
    assert!(shown.contains("asked tower"), "{shown}");
}

#[tokio::test]
async fn doctor_repeats_what_the_daemon_noticed() {
    let state = Status {
        problems: vec![murmur_proto::Failure {
            code: "room.removed".into(),
            message: "this machine was removed from the room".into(),
            why: "another machine removed it".into(),
            fix: "run `murmur leave`".into(),
        }],
        ..status()
    };
    let mut world = World::new();
    assert_eq!(world.run(&["doctor"], daemon(state, vec![])).await, 1);
    let shown = world.out.text();
    assert!(shown.contains("was removed from the room") && shown.contains("1 problem"));
}
