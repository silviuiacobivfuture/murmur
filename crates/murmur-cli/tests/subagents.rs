//! The subagents of an agent in the terminal, and messages to one of them.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use murmur_proto::{
    Delivery, EndedSubagent, Facts, Reply, Request, Sent, Status, Subagent, SubagentAsk,
    SubagentEnd,
};

fn with_subagents() -> Status {
    let mut state = status();
    let runs = |id: &str, kind: &str| Subagent {
        id: id.into(),
        kind: kind.into(),
        since: NOW - 240_000,
        task: "Find the login".into(),
        doing: "Read: session.rs".into(),
    };
    let ended = EndedSubagent {
        id: "c9d8".into(),
        kind: "Plan".into(),
        task: String::new(),
        since: NOW - 300_000,
        at: NOW - 60_000,
        how: SubagentEnd::Done,
        said: "Three steps".into(),
    };
    let desk = state.machines.iter_mut().find(|m| m.name == label("desk"));
    desk.unwrap().facts = Some(Facts {
        subagents: [(
            label("builder"),
            vec![runs("a3f0", "Explore"), runs("a377", "general-purpose")],
        )]
        .into(),
        ended_subagents: [(label("builder"), vec![ended])].into(),
        ..Facts::default()
    });
    state
}

fn answer(state: Delivery) -> impl FnMut(&Request) -> Reply + Send + 'static {
    move |request| match request {
        Request::Status => Reply::Status(with_subagents()),
        _ => Reply::Sent {
            messages: vec![Sent {
                id: message(9, "").id,
                to: "builder@desk".parse().unwrap(),
                state,
            }],
        },
    }
}

#[tokio::test]
async fn agents_shows_what_each_subagent_does_and_how_it_ended() {
    let mut world = World::new();
    let code = world.run(&["agents"], answer(Delivery::Ready)).await;
    let text = world.out.text();
    assert_eq!(code, 0, "{text}");
    println!("{text}");
    for part in [
        "Subagents of builder@desk",
        "a3f0",
        "● working",
        "4m",
        "Find the login",
        "Read: session.rs",
        "✓ done",
        "Three steps",
    ] {
        assert!(text.contains(part), "{part}: {text}");
    }
}

#[tokio::test]
async fn a_message_names_one_subagent_by_the_start_of_its_id_or_kind() {
    for (typed, wanted) in [
        ("a3f", "a3f0"),
        ("expl", "a3f0"),
        ("c9", "c9d8"),
        ("zz", "zz"),
    ] {
        let mut world = World::new();
        let line = ["send", "builder@desk", "hi", "--to-subagent", typed];
        assert_eq!(world.run(&line, answer(Delivery::Ready)).await, 0);
        let tell = SubagentAsk::Tell {
            agent: "builder@desk".parse().unwrap(),
            subagent: wanted.into(),
            text: "hi".into(),
            through: false,
        };
        assert_eq!(world.changes(), [Request::Subagents(tell)]);
        assert!(
            world.out.text().contains("○ waiting"),
            "{}",
            world.out.text()
        );
    }
    let mut world = World::new();
    let line = ["send", "builder@desk", "hi", "--to-subagent", "a3"];
    assert_ne!(world.run(&line, answer(Delivery::Ready)).await, 0);
    assert!(world.err.text().contains("more than one subagent"));
    assert!(world.changes().is_empty());
}

#[tokio::test]
async fn it_says_that_the_subagent_ended_first_and_what_to_do() {
    let mut world = World::new();
    let line = ["send", "builder@desk", "hi", "--to-subagent", "a3f0"];
    assert_eq!(world.run(&line, answer(Delivery::Expired)).await, 1);
    let text = world.out.text();
    assert!(text.contains("✗ ended before it arrived"), "{text}");
    assert!(text.contains("--through-agent"), "{text}");
}

#[tokio::test]
async fn only_the_human_writes_to_subagents_and_only_text() {
    let line = ["send", "builder@desk", "hi", "--to-subagent", "a3f0"];
    let mut world = World::new();
    world.env.inside_claude = true;
    assert_ne!(world.run(&line, answer(Delivery::Ready)).await, 0);
    assert!(world.changes().is_empty());
    assert!(
        world.err.text().contains("cli.by_hand"),
        "{}",
        world.err.text()
    );
    for more in [&["--file", "x"][..], &["--as", "builder"], &["--ask-each"]] {
        let mut world = World::new();
        let line = [&line[..], more].concat();
        assert_ne!(world.run(&line, answer(Delivery::Ready)).await, 0);
        assert!(world.changes().is_empty(), "{more:?}");
    }
    let mut world = World::new();
    let group = ["send", "@all", "hi", "--to-subagent", "a3f0"];
    assert_ne!(world.run(&group, answer(Delivery::Ready)).await, 0);
    assert!(world.changes().is_empty());
}
