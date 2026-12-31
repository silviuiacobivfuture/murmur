//! Who is asked to take part in a new room, and who leads there.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{World, empty, label, status};
use murmur_proto::{
    ArrangeAsk, ElsewhereAgent, FoundClaude, Lack, LoginAsk, LoginInfo, LoginReply, Reply, Request,
    RoomSettings,
};

fn claude(session: &str, title: &str, room: Option<&str>) -> FoundClaude {
    FoundClaude {
        claude_session: session.into(),
        title: title.into(),
        folder: format!("/work/{session}"),
        is_open: true,
        agent: room.map(|room| ElsewhereAgent {
            name: label(title),
            room: label(room),
            leads: true,
        }),
    }
}

/// A room without agents, where everybody who is added counts.
fn room(claudes: Vec<FoundClaude>, waits: bool) -> impl FnMut(&Request) -> Reply + Send {
    let mut now = status();
    now.lead = None;
    now.settings = RoomSettings {
        lacks: vec![Lack::Lead, Lack::Worker],
        ..RoomSettings::default()
    };
    for machine in &mut now.machines {
        machine.agents.clear();
    }
    let known = status();
    let agent = known.machines.iter().flat_map(|one| &one.agents).next();
    let agent = agent.expect("an agent in the example").clone();
    move |request| match request {
        Request::Status => Reply::Status(now.clone()),
        Request::Arrange(ArrangeAsk::FindClaudes) => Reply::Claudes {
            claudes: claudes.clone(),
            failure: None,
        },
        Request::EnableAgent { switch: true, .. } if waits => common::refuse("pin.locked"),
        Request::EnableAgent { title, .. } => {
            let name = title.clone().unwrap().to_lowercase();
            let this = now.machines.iter_mut().find(|one| one.is_this).unwrap();
            let mut agent = agent.clone();
            agent.name = label(&name);
            this.agents.push(agent);
            let address: murmur_core::Address = format!("{name}@{}", this.name).parse().unwrap();
            now.lead.get_or_insert_with(|| address.clone());
            // The first one leads, and the next one works.
            now.settings.lacks.remove(0);
            Reply::Enabled { address }
        }
        _ => Reply::Done,
    }
}

fn sessions(world: &World) -> Vec<(String, bool)> {
    let one = |request: Request| match request {
        Request::EnableAgent {
            claude_session,
            switch,
            ..
        } => Some((claude_session, switch)),
        _ => None,
    };
    world.changes().into_iter().filter_map(one).collect()
}

fn some() -> Vec<FoundClaude> {
    vec![
        claude("a", "Shop", None),
        claude("b", "Web", None),
        claude("c", "docs", Some("old")),
    ]
}

#[tokio::test]
async fn the_one_that_leads_is_added_first() {
    let mut world = World::new();
    // Yes, the first and the third, of which the second leads.
    world.person(&["", "1 3", "2"]);
    let code = world.run(&["room", "agents"], room(some(), false)).await;
    let shown = world.out.text() + &world.err.text();
    assert_eq!(code, 0, "{shown}");
    assert_eq!(sessions(&world), [("c".into(), true), ("a".into(), false)]);
    assert!(shown.contains("Leaves the room old, which is then without a lead"));
    assert!(shown.contains("The room is ready"), "{shown}");
    assert!(shown.contains("from its next prompt on"), "{shown}");
}

#[tokio::test]
async fn one_agent_is_not_enough() {
    let mut world = World::new();
    world.person(&["", "2"]);
    let code = world.run(&["room", "agents"], room(some(), false)).await;
    let shown = world.out.text() + &world.err.text();
    assert_eq!(code, 0, "{shown}");
    assert_eq!(sessions(&world), [("b".into(), false)]);
    assert!(
        shown.contains("not ready yet: it needs a worker"),
        "{shown}"
    );
}

#[tokio::test]
async fn nobody_is_added_without_a_yes() {
    let mut world = World::new();
    world.person(&["n"]);
    let code = world.run(&["room", "agents"], room(some(), false)).await;
    let shown = world.out.text() + &world.err.text();
    assert_eq!(code, 0, "{shown}");
    assert!(sessions(&world).is_empty());
    assert!(shown.contains("it needs a lead and a worker"), "{shown}");
}

#[tokio::test]
async fn one_that_is_refused_does_not_keep_the_others_out() {
    let mut world = World::new();
    world.person(&["", "2 3", "2"]);
    let code = world.run(&["room", "agents"], room(some(), true)).await;
    let shown = world.out.text() + &world.err.text();
    assert_eq!(code, 0, "{shown}");
    assert!(shown.contains("pin.locked"), "{shown}");
    assert!(sessions(&world).contains(&("b".into(), false)));
}

#[tokio::test]
async fn a_script_is_not_asked() {
    let mut world = World::new();
    let code = world.run(&["room", "agents"], room(some(), false)).await;
    assert_ne!(code, 0);
    assert!(sessions(&world).is_empty());
    assert!(world.err.text().contains("/murmur"), "{}", world.err.text());
}

/// Setup asks right after the room is there.
#[tokio::test]
async fn a_new_room_asks_for_its_agents() {
    let mut world = World::new();
    world.person(&[
        "",
        "3",
        "",
        "tower",
        "correct horse",
        "correct horse",
        "n",
        "",
        "1 2",
        "1",
    ]);
    let mut inner = room(some(), false);
    let mut is_there = false;
    let reply = move |request: &Request| match request {
        Request::Status if !is_there => Reply::Status(empty()),
        Request::FindRooms => Reply::Rooms {
            rooms: vec![],
            silent: vec![],
        },
        Request::CreateRoom { .. } => {
            is_there = true;
            Reply::Done
        }
        request => inner(request),
    };
    let code = world.run(&["setup"], reply).await;
    let shown = world.out.text() + &world.err.text();
    assert_eq!(code, 0, "{shown}");
    assert_eq!(sessions(&world), [("a".into(), false), ("b".into(), false)]);
}

/// Else a bare "PIN:" comes after the room was made, and nobody knows for what.
#[tokio::test]
async fn whoever_has_a_pin_hears_that_the_room_is_there_and_why_it_is_asked() {
    let mut others = room(some(), false);
    let mut is_open = false;
    let daemon = move |request: &Request| match request {
        Request::Status => {
            let Reply::Status(mut now) = others(request) else {
                panic!("no status");
            };
            now.pin_set = true;
            Reply::Status(now)
        }
        Request::Arrange(ArrangeAsk::FindClaudes) if !is_open => common::refuse("control.locked"),
        Request::Unlock { .. } => {
            is_open = true;
            Reply::Done
        }
        other => others(other),
    };
    let mut world = World::new();
    world.person(&["n"]);
    world.pins(&["1234"]);
    let line = ["room", "new", "shop", "--machine", "desk", "--default-pin"];
    let mut daemon = daemon;
    let with_defaults = move |request: &Request| match request {
        Request::Defaults(_) => Reply::Defaults {
            password: true,
            pin: true,
        },
        Request::Login(LoginAsk::Show) => Reply::Login(LoginReply::State(LoginInfo {
            has_password: true,
            ..LoginInfo::default()
        })),
        other => daemon(other),
    };
    assert_eq!(
        world.run(&line, with_defaults).await,
        0,
        "{}",
        world.err.text()
    );
    let said = world.err.text();
    assert!(
        said.contains("The room is there. murmur needs its PIN"),
        "{said}"
    );
}
