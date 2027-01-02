//! What `murmur room` shows, and the names in the JSON output.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use murmur_proto::{HumanInfo, Lack, Reply, Request, Status};

/// What `murmur room` prints.
async fn shown(state: Status) -> String {
    let mut world = World::new();
    assert_eq!(world.run(&["room"], careful(state)).await, 0);
    world.out.text()
}

#[tokio::test]
async fn a_room_is_shown_in_full() {
    let mut state = with_tasks();
    state.lead = Some("notes@desk".parse().unwrap());
    state.humans = vec![HumanInfo {
        name: Some(label("ann")),
        is_owner: true,
        is_you: true,
        machines: vec![label("desk")],
        chat: None,
    }];
    let text = shown(state).await;
    let mut at = 0;
    for part in [
        "home\n",
        "Ready: it has a lead and a worker.",
        "Lead\n  notes@desk\n",
        "Project SHOP\n  builder@desk, worker\n  reviewer@laptop, reviewer\n",
        "Everything that customers see",
        "Written by you",
        "Messages between its agents: not set",
        "Tasks: on, in SHOP",
        "Language of tasks: English",
        "Who finishes tasks: a reviewer",
        "Tasks that others write: you are asked before one begins",
        "SHOP, The shop: 3 open tasks, light checks, “Checking” means Review",
        "Machines\n  desk, ",
        "ann, which is you, owns the room",
        "PIN of this room: not set",
        "Default PIN for new rooms here: not set",
    ] {
        let next = text[at..].find(part);
        at += next.unwrap_or_else(|| panic!("{part} is missing or too early: {text}"));
    }
}

#[tokio::test]
async fn a_room_says_what_it_lacks_and_for_whom_its_policy_does_not_count() {
    let mut state = with_tasks();
    state.settings.lacks = vec![Lack::Lead, Lack::Worker];
    state.settings.approval = Some(murmur_core::Policy::Auto);
    state.settings.agents[1].counts = false;
    let text = shown(state).await;
    assert!(
        text.contains("needs a worker, and murmur chooses a lead"),
        "{text}"
    );
    assert!(text.contains("Messages between its agents: auto"), "{text}");
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let part = "Without a project notes@desk, gets no tasks. It came later";
    assert!(text.contains(part), "{text}");
    assert!(
        text.contains("`murmur policy include notes@desk`"),
        "{text}"
    );

    let mut world = World::new();
    assert_eq!(world.run(&["room"], daemon(empty(), vec![])).await, 0);
    assert!(world.out.text().contains("murmur setup"));
}

#[tokio::test]
async fn a_room_as_json_has_all_that_is_shown() {
    let mut world = World::new();
    let mut others = careful(with_tasks());
    let daemon = move |request: &Request| match request {
        Request::Defaults(_) => Reply::Defaults {
            password: true,
            pin: false,
        },
        other => others(other),
    };
    assert_eq!(world.run(&["room", "--json"], daemon).await, 0);
    let json = world.json();
    assert_eq!(json["room"], "home");
    assert_eq!(json["settings"]["projects"][0]["key"], "SHOP");
    assert_eq!(json["settings"]["agents"][0]["project"], "SHOP");
    assert_eq!(json["defaults"]["password"], true);
    assert_eq!(json["defaults"]["pin"], false);
}

/// Every field of a value, with those inside of it.
fn fields(value: &serde_json::Value, found: &mut Vec<String>) {
    match value {
        serde_json::Value::Array(items) => items.iter().for_each(|item| fields(item, found)),
        serde_json::Value::Object(all) => {
            for (name, value) in all {
                found.push(name.clone());
                fields(value, found);
            }
        }
        _ => {}
    }
}

#[tokio::test]
async fn json_has_only_the_names_that_people_see() {
    let mut state = with_tasks();
    state.lead = Some("builder@desk".parse().unwrap());
    let lines: [&[&str]; 9] = [
        &["status"],
        &["room"],
        &["room", "list"],
        &["agents"],
        &["lead"],
        &["policy"],
        &["plane"],
        &["requests"],
        &["history"],
    ];
    for line in lines {
        let mut world = World::new();
        let line = [line, &["--json"]].concat();
        let items = vec![message(7, "hello")];
        assert_eq!(world.run(&line, daemon(state.clone(), items)).await, 0);
        let mut names = Vec::new();
        fields(&world.json(), &mut names);
        for old in ["session", "orchestrator", "team", "home"] {
            let left = names.iter().find(|name| name.contains(old));
            assert_eq!(left, None, "{line:?}");
        }
    }
}
