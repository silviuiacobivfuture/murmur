//! The main machine, a room's home, and requests to move them.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use murmur_proto::{
    EntryId, Holding, InboxItem, Reply, Request, Role, RoleRequest, RoomInfo, Status, Waiting,
};

const ID: EntryId = EntryId {
    author: DESK,
    sequence: 5,
};
const SHORT: &str = "aaaaaa-5";

fn request() -> RoleRequest {
    RoleRequest {
        id: ID,
        role: Role::Main,
        from: label("desk"),
        holder: label("desk"),
        to: label("laptop"),
        at: NOW - 60_000,
        holder_accepted: false,
        receiver_accepted: false,
        is_side: true,
        is_page: true,
        holder_away: false,
    }
}

fn waiting(request: RoleRequest) -> Status {
    Status {
        role_requests: vec![request],
        ..with_roles()
    }
}

/// A person with two rooms, whose request is in the other one.
fn elsewhere() -> (Status, Vec<InboxItem>) {
    let mut status = with_roles();
    for name in ["home", "office"] {
        status.rooms.push(RoomInfo {
            id: name.into(),
            name: label(name),
            owner: None,
            is_own: true,
            is_shown: name == "home",
            machines: 2,
            online: 2,
            waiting: 0,
            agents: Vec::new(),
            pin_set: None,
            is_ready: None,
            brief: None,
            members: Vec::new(),
            has_page: false,
        });
    }
    let item = InboxItem {
        room: "office".into(),
        room_name: label("office"),
        what: Waiting::Role { request: request() },
    };
    (status, vec![item])
}

fn daemon(status: Status, items: Vec<InboxItem>) -> impl FnMut(&Request) -> Reply + Send {
    let mut others = common::daemon(status, vec![]);
    move |request| match request {
        Request::Inbox => Reply::Inbox {
            items: items.clone(),
            more: false,
        },
        _ => others(request),
    }
}

fn answer(allow: bool) -> Request {
    Request::AnswerRole { id: ID, allow }
}

#[tokio::test]
async fn the_main_machine_and_the_order_are_shown() {
    let mut world = World::new();
    let mut state = with_roles();
    state.roles.main.as_mut().unwrap().state = Holding::Replaced;
    state.roles.main.as_mut().unwrap().standing_in = Some(label("laptop"));
    assert_eq!(world.run(&["main"], daemon(state.clone(), vec![])).await, 0);
    let text = world.out.text();
    assert!(text.contains("desk  this one  is gone. laptop stands in for it"));
    assert!(text.contains("https://desk.example.ts.net:47801"), "{text}");
    assert!(text.contains("takes over: laptop."), "{text}");

    let mut world = World::new();
    world
        .run(&["main", "--json"], daemon(state.clone(), vec![]))
        .await;
    let json = world.json();
    assert_eq!(json["main"]["standing_in"], "laptop");
    assert_eq!(json["order"][1], "laptop");
    assert!(json["request"].is_null());

    let mut world = World::new();
    let line = ["main", "order", "laptop", "desk", "laptop"];
    assert_eq!(world.run(&line, daemon(state, vec![])).await, 0);
    let order = vec![label("laptop"), label("desk")];
    assert_eq!(world.changes(), [Request::SetMainOrder { order }]);
}

#[tokio::test]
async fn asking_moves_nothing_and_says_where_to_accept() {
    for (line, role) in [
        (&["main", "laptop"][..], Role::Main),
        (&["lead", "--on", "laptop"], Role::Lead),
    ] {
        let mut world = World::new();
        let request = RoleRequest { role, ..request() };
        let code = world.run(line, daemon(waiting(request), vec![])).await;
        assert_eq!(code, 0, "{}", world.err.text());
        let to = label("laptop");
        assert_eq!(world.changes(), [Request::AskRole { role, to }]);
        let text = world.out.text();
        assert!(text.contains("Nothing moves until you accept"), "{text}");
        assert!(text.contains(&format!("murmur requests accept {SHORT}")));
        assert!(text.contains("on laptop too"), "{text}");
    }
    let mut world = World::new();
    world.run(&["lead"], daemon(with_roles(), vec![])).await;
    assert!(world.out.text().contains("New leads on  desk  this one"));
}

#[tokio::test]
async fn accepting_takes_a_person_and_a_yes() {
    let line = ["requests", "accept", SHORT];
    let mut world = World::new();
    world.person(&["y"]);
    let code = world.run(&line, daemon(waiting(request()), vec![])).await;
    assert_eq!(code, 0, "{}", world.err.text());
    assert_eq!(world.changes(), [answer(true)]);
    assert!(world.err.text().contains("An agent can also ask"));
    assert!(world.out.text().contains("until you accept it on laptop"));

    // The other side was first.
    let mut world = World::new();
    world.person(&["y"]);
    let request_there = RoleRequest {
        receiver_accepted: true,
        ..request()
    };
    world
        .run(&line, daemon(waiting(request_there), vec![]))
        .await;
    assert!(world.out.text().contains("It moves to laptop now"));

    // Only Enter is a no.
    let mut world = World::new();
    world.person(&[""]);
    let code = world.run(&line, daemon(waiting(request()), vec![])).await;
    assert_ne!(code, 0);
    assert!(world.changes().is_empty());
}

#[tokio::test]
async fn an_agent_or_a_script_cannot_accept() {
    for (inside_claude, has_terminal, json) in [
        (true, true, false),
        (false, false, false),
        (false, true, true),
    ] {
        let mut world = World::new();
        world.env.inside_claude = inside_claude;
        if has_terminal {
            world.person(&[]);
        }
        let mut line = vec!["requests", "accept", SHORT];
        line.extend(json.then_some("--json"));
        let code = world.run(&line, daemon(waiting(request()), vec![])).await;
        assert_eq!(code, 2);
        assert!(world.changes().is_empty());
        let said = world.err.text() + &world.out.text();
        assert!(said.contains("cli.by_hand"), "{said}");
    }
    let mut world = World::new();
    world.env.inside_claude = true;
    let on = ["agents", "allow-start", "on"];
    assert_eq!(world.run(&on, daemon(with_roles(), vec![])).await, 2);
    assert!(world.changes().is_empty());
    // What only takes something away is no danger.
    let off = ["agents", "allow-start", "off"];
    let mut world = World::new();
    assert_eq!(world.run(&off, daemon(with_roles(), vec![])).await, 0);
    assert_eq!(world.changes(), [Request::AllowStart { allowed: false }]);
}

#[tokio::test]
async fn where_only_the_page_counts_it_says_so() {
    let mut world = World::new();
    world.person(&[]);
    let alone = RoleRequest {
        holder: label("laptop"),
        to: label("desk"),
        is_side: false,
        holder_away: true,
        ..request()
    };
    let status = waiting(alone);
    let line = ["requests", "accept", SHORT];
    let code = world.run(&line, daemon(status.clone(), vec![])).await;
    assert_ne!(code, 0);
    assert!(world.changes().is_empty());
    let said = world.err.text();
    assert!(said.contains("role.page_only"), "{said}");
    assert!(said.contains("https://desk.example.ts.net:47801"), "{said}");

    let mut world = World::new();
    world.run(&["requests"], daemon(status, vec![])).await;
    assert!(
        world
            .out
            .text()
            .contains("only an answer on the page of desk")
    );
}

#[tokio::test]
async fn refusing_and_taking_back_need_no_question() {
    for (word, change) in [
        ("deny", answer(false)),
        ("withdraw", Request::CancelRole { id: ID }),
    ] {
        let mut world = World::new();
        let line = ["requests", word, SHORT];
        let code = world.run(&line, daemon(waiting(request()), vec![])).await;
        assert_eq!(code, 0, "{}", world.err.text());
        assert_eq!(world.changes(), [change]);
    }
    let mut world = World::new();
    let line = ["requests", "deny", "bbbbbb-9"];
    let code = world.run(&line, daemon(waiting(request()), vec![])).await;
    assert_ne!(code, 0);
    assert!(world.err.text().contains("murmur requests"));
}

#[tokio::test]
async fn a_request_in_another_room_is_found_and_answered_there() {
    let (status, items) = elsewhere();
    let mut world = World::new();
    let code = world
        .run(&["requests"], daemon(status.clone(), items.clone()))
        .await;
    assert_eq!(code, 0, "{}", world.err.text());
    let text = world.out.text();
    assert!(text.contains("in your room office"), "{text}");

    let mut world = World::new();
    let line = ["requests", "deny", SHORT];
    world
        .run(&line, daemon(status.clone(), items.clone()))
        .await;
    let room = "office".to_owned();
    let expected = [Request::Inbox, Request::Select { room }, answer(false)];
    assert_eq!(world.changes(), expected);

    let mut world = World::new();
    let line = ["requests", "--json"];
    world.run(&line, daemon(status, items)).await;
    let json = world.json();
    assert_eq!(json["requests"][0]["room"], "office");
    assert_eq!(json["requests"][0]["request"]["to"], "laptop");
}

#[tokio::test]
async fn the_pin_is_asked_for_where_the_daemon_wants_it() {
    let mut world = World::new();
    world.pins(&["4071"]);
    let mut is_open = false;
    let locked = move |request: &Request| match request {
        Request::Status => Reply::Status(with_roles()),
        Request::Unlock { .. } => {
            is_open = true;
            Reply::Done
        }
        _ if is_open => Reply::Done,
        _ => refuse("control.locked"),
    };
    let code = world.run(&["main", "order", "laptop"], locked).await;
    assert_eq!(code, 0, "{}", world.err.text());
    assert_eq!(world.changes().len(), 3);

    let mut world = World::new();
    world.env.inside_claude = true;
    world.pins(&[]);
    let locked = |request: &Request| match request {
        Request::Status => Reply::Status(with_roles()),
        _ => refuse("control.locked"),
    };
    assert_ne!(world.run(&["main", "laptop"], locked).await, 0);
    assert!(world.err.text().contains("control.locked"));
}
