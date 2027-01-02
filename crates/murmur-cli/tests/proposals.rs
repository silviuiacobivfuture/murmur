//! What agents propose, and how the Human answers in the place of the lead.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use murmur_proto::{
    Judged, NamedAct, Proposal, Reply, Request, Sender, TaskAct, TaskAsk, TaskList,
};

fn acts(world: &World) -> Vec<(NamedAct, bool)> {
    let changes = world.changes().into_iter();
    let act = |request| match request {
        Request::Task(TaskAsk::Act { from, act, sure }) => {
            assert_eq!(from, Sender::User);
            Some((act, sure))
        }
        _ => None,
    };
    changes.filter_map(act).collect()
}

fn proposal() -> Proposal {
    Proposal {
        key: "1a2b3c4d".into(),
        by: "builder@desk".parse().ok(),
        project: Some("SHOP".into()),
        about: None,
        title: "Customers can pay by card".into(),
        text: "Why: many give up.".into(),
        at: NOW - 60_000,
        answer: None,
    }
}

fn proposing() -> impl FnMut(&Request) -> Reply + Send + 'static {
    let mut others = careful(with_tasks());
    move |request| match request {
        Request::Task(TaskAsk::List { .. }) => Reply::Tasks(TaskList {
            proposals: vec![proposal()],
            tasks: with_tasks().tasks,
            more: false,
            problem: None,
        }),
        Request::Task(TaskAsk::Act { .. }) => Reply::Done,
        other => others(other),
    }
}

#[tokio::test]
async fn proposals_are_beside_the_tasks_and_alone() {
    for line in [&["tasks"][..], &["tasks", "proposals"]] {
        let mut world = World::new();
        world.env.width = Some(200);
        assert_eq!(world.run(line, proposing()).await, 0);
        let text = world.out.text();
        for part in ["Customers can pay by card", "1a2b3c4d", "builder@desk"] {
            assert!(text.contains(part), "{part} in {text}");
        }
        assert!(text.contains("waits for the lead"), "{text}");
    }
}

#[tokio::test]
async fn the_human_answers_a_proposal_by_hand() {
    let judge = |verdict, task: Option<&str>, note: &str| TaskAct::Judge {
        proposal: "1a2b3c4d".into(),
        verdict,
        task: task.map(Into::into),
        note: note.into(),
    };
    for (line, expected) in [
        (&["added"][..], judge(Judged::Added, None, "")),
        (
            &["joined", "SHOP-1"],
            judge(Judged::Joined, Some("SHOP-1"), ""),
        ),
        (
            &["refused", "--why", "We have it"],
            judge(Judged::Refused, None, "We have it"),
        ),
    ] {
        let line = [&["tasks", "answer", "1a2b3c4d"], line].concat();
        let mut world = World::new();
        world.person(&[]);
        assert_eq!(world.run(&line, proposing()).await, 0, "{line:?}");
        assert_eq!(acts(&world), [(expected, true)]);
        // An agent must not do it in the Human's name.
        let mut world = World::new();
        world.env.inside_claude = true;
        assert_ne!(world.run(&line, proposing()).await, 0);
        assert!(acts(&world).is_empty());
    }
    // It does not say with which task.
    let mut world = World::new();
    world.person(&[]);
    let line = ["tasks", "answer", "1a2b3c4d", "joined"];
    assert_eq!(world.run(&line, proposing()).await, 2);
    assert!(acts(&world).is_empty());
}

#[tokio::test]
async fn a_comment_is_written_to_a_task() {
    let mut world = World::new();
    world.person(&[]);
    let line = ["tasks", "comment", "shop-1", "The bank is closed"];
    assert_eq!(world.run(&line, careful(with_tasks())).await, 0);
    let comment = TaskAct::Comment {
        task: "SHOP-1".into(),
        text: "The bank is closed".into(),
    };
    assert_eq!(acts(&world), [(comment, false)]);
}
