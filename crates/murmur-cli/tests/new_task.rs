//! A new task, and who gets it.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use murmur_proto::{NamedAct, Request, Sender, TaskAct, TaskAsk};

/// What was done to tasks, and whether it was repeated in spite of the form.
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

#[tokio::test]
async fn a_new_task_is_asked_for_and_repeated_only_if_wanted() {
    let mut others = careful(with_tasks());
    let daemon = move |request: &Request| match request {
        Request::Task(TaskAsk::Act { sure: false, .. }) => refuse("task.alike"),
        other => others(other),
    };
    let mut world = World::new();
    let title = "Customers can pay by card";
    world.person(&["short", title, "They ask for it", "A card works", "", "y"]);
    assert_eq!(world.run(&["tasks", "new"], daemon).await, 0);
    let acts = acts(&world);
    assert_eq!(
        acts.iter().map(|(_, sure)| *sure).collect::<Vec<_>>(),
        [false, true]
    );
    let TaskAct::New { project, draft, .. } = &acts[1].0 else {
        panic!("{acts:?}");
    };
    assert_eq!(*project, None);
    assert_eq!(draft.title, title);
    assert_eq!(draft.done_when, "A card works");
}

#[tokio::test]
async fn a_new_task_goes_to_an_agent_at_once() {
    let text = ["--why", "They ask for it", "--done", "A card works"];
    let new = ["tasks", "new", "Customers can pay by card"];
    let line = |more: &[&'static str]| [&new[..], &text, more].concat();
    let mut world = World::new();
    world.person(&[""]);
    let to = ["--to", "api@desk"];
    assert_eq!(world.run(&line(&to), careful(with_tasks())).await, 0);
    let [
        (TaskAct::New { .. }, _),
        (TaskAct::Give { task, to, .. }, false),
    ] = &acts(&world)[..]
    else {
        panic!("{:?}", acts(&world));
    };
    assert_eq!(
        (task.as_str(), to.to_string()),
        ("SHOP-1", "api@desk".into())
    );

    // The task is there, and the answer says so, also if the agent does not get it.
    let mut others = careful(with_tasks());
    let daemon = move |request: &Request| match request {
        Request::Task(TaskAsk::Act {
            act: TaskAct::Give { .. },
            ..
        }) => refuse("task.not_allowed"),
        other => others(other),
    };
    let mut world = World::new();
    world.person(&[""]);
    assert_eq!(world.run(&line(&["--to", "api@desk"]), daemon).await, 1);
    let said = world.err.text();
    assert!(
        said.contains("Created SHOP-1") && said.contains("task.not_allowed"),
        "{said}"
    );

    // Nothing is created for a name that is none, and nobody works on a goal.
    for more in [&["--to", "api"][..], &["--to", "api@desk", "--goal"]] {
        let mut world = World::new();
        assert_ne!(world.run(&line(more), careful(with_tasks())).await, 0);
        assert_eq!(acts(&world), []);
    }
}
