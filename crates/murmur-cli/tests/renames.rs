//! New names for rooms and agents, and which policy counts in a team.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use murmur_core::{Line, Policy, Verdict};
use murmur_proto::{ArrangeAsk, Reply, Request, TeamAsk};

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
async fn policies_of_teams_are_listed_and_explained() {
    let mut state = with_tasks();
    let settings = state.teams[0].settings.as_mut().unwrap();
    settings.approval = Some(Policy::Auto);
    settings.members[1].approval = Some(Policy::Block);
    let mut world = World::new();
    assert_eq!(world.run(&["policy"], careful(state.clone())).await, 0);
    let text = world.out.text();
    assert!(text.contains("@core, among its members: auto"), "{text}");
    assert!(text.contains("reviewer@laptop in @core: block"), "{text}");

    let mut world = World::new();
    world
        .run(&["policy", "--json"], careful(state.clone()))
        .await;
    assert_eq!(world.json()["teams"][0]["policy"], "auto");

    let mut others = careful(state);
    let mut world = World::new();
    let daemon = move |request: &Request| match request {
        Request::Team(TeamAsk::Why { .. }) => Reply::Why(Verdict {
            policy: Policy::Auto,
            because: Line::Team {
                team: label("core"),
            },
        }),
        other => others(other),
    };
    let line = ["policy", "why", "reviewer@laptop", "--from", "builder@desk"];
    assert_eq!(world.run(&line, daemon).await, 0);
    assert!(world.out.text().contains("both are in @core"));
}
