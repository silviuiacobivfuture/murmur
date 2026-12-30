//! New names for rooms and agents, and which policy counts in a room.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use murmur_core::{Line, Policy, Verdict};
use murmur_proto::{ArrangeAsk, Reply, Request, RoomAsk};

#[tokio::test]
async fn the_human_renames_rooms_and_agents() {
    let mut world = World::new();
    world.person(&[]);
    let line = ["room", "rename", "home", "house"];
    assert_eq!(world.run(&line, careful(with_tasks())).await, 0);
    let name = label("house");
    let expected = Request::Arrange(ArrangeAsk::RenameRoom { name });
    assert!(world.changes().contains(&expected), "{:?}", world.changes());
    let select = Request::Select {
        room: "home".into(),
    };
    assert!(world.changes().contains(&select));

    for (typed, name) in [("smith", Some(label("smith"))), ("--claude", None)] {
        let mut world = World::new();
        let line = ["agents", "rename", "builder@desk", typed];
        assert_eq!(world.run(&line, careful(with_tasks())).await, 0);
        let agent = "builder@desk".parse().unwrap();
        let expected = Request::Arrange(ArrangeAsk::RenameAgent { agent, name });
        assert_eq!(world.changes(), [expected]);
    }

    let mut world = World::new();
    let line = ["agents", "rename", "builder@desk", "notes"];
    assert_ne!(world.run(&line, careful(with_tasks())).await, 0);
    assert_eq!(world.changes(), []);
}

#[tokio::test]
async fn only_the_lead_can_be_renamed_to_lead() {
    for (leads, name) in [(true, Some(label("lead"))), (false, None)] {
        let mut state = with_tasks();
        state.lead = leads.then(|| "builder@desk".parse().unwrap());
        let mut world = World::new();
        let line = ["agents", "rename", "builder@desk", "lead"];
        assert_eq!(world.run(&line, careful(state)).await == 0, leads);
        let agent = "builder@desk".parse().unwrap();
        let expected = Request::Arrange(ArrangeAsk::RenameAgent { agent, name });
        assert_eq!(world.changes().contains(&expected), leads);
    }
}

#[tokio::test]
async fn the_policy_of_a_room_is_listed_and_explained() {
    let mut state = with_tasks();
    state.settings.approval = Some(Policy::Auto);
    state.settings.agents[2].counts = false;
    let mut world = World::new();
    assert_eq!(world.run(&["policy"], careful(state.clone())).await, 0);
    let text = world.out.text();
    let line = "Between all agents of the room: auto. It does not count yet for reviewer@laptop";
    assert!(text.contains(line), "{text}");
    // Each agent with what counts for it, and not only below all of them.
    let row = |of: &str| text.lines().find(|line| line.contains(of)).unwrap();
    assert!(row("builder@desk").contains("the room"), "{text}");
    assert!(!row("reviewer@laptop").contains("the room"), "{text}");

    let mut world = World::new();
    world
        .run(&["policy", "--json"], careful(state.clone()))
        .await;
    assert_eq!(world.json()["room"], "auto");

    for (because, said) in [
        (Line::Room, "the room has a setting"),
        (Line::Kept, "from before murmur 0.5"),
    ] {
        let mut others = careful(state.clone());
        let mut world = World::new();
        let daemon = move |request: &Request| match request {
            Request::Room(RoomAsk::Why { .. }) => Reply::Why(Verdict {
                policy: Policy::Auto,
                because,
            }),
            other => others(other),
        };
        let line = ["policy", "why", "reviewer@laptop", "--from", "builder@desk"];
        assert_eq!(world.run(&line, daemon).await, 0);
        assert!(world.out.text().contains(said), "{}", world.out.text());
    }
}
