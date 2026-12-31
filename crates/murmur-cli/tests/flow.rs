//! The way of work of a project in a terminal.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use common::*;
use murmur_proto::{Failure, Preset, Reply, Request, TaskAsk, TaskFlows};

/// Answers with this instead of the usual one.
fn with(flows: TaskFlows) -> impl FnMut(&Request) -> Reply + Send {
    let mut others = careful(with_tasks());
    move |request| match request {
        Request::Task(TaskAsk::Flow { .. }) => Reply::Flows(flows.clone()),
        other => others(other),
    }
}

#[tokio::test]
async fn it_shows_the_stages_whose_turn_it_is_and_what_is_stuck() {
    let mut world = World::new();
    let line = ["tasks", "flow", "shop"];
    assert_eq!(world.run(&line, careful(with_tasks())).await, 0);
    let ask = Request::Task(TaskAsk::Flow {
        project: Some("SHOP".into()),
    });
    assert_eq!(world.changes(), [ask]);
    let text = world.out.text();
    for part in [
        "To do 1 → In work 1 → You finish it 1 → Done 0",
        "Checks: Light. The reviewer finishes the tasks.",
        "SHOP-1  Ready for you to finish, for 1h",
        "SHOP-3  Longer than usual, for 2h",
        "In work (1, usually 1h)",
        "Turn of builder@desk, here for 2h, given back 1 time",
        "builder@desk  worker, works on SHOP-3",
        "reviewer@laptop  reviewer, away",
        "14 tasks done",
        "80% accepted without a return",
        "1 task opened again after Done",
    ] {
        assert!(text.contains(part), "{part} in {text}");
    }
    assert!(!text.contains('\x1b'), "{text}");
    let at = |part: &str| text.find(part).unwrap();
    assert!(at("Waits for you (1)") < at("Does not go on (1)"));
}

#[tokio::test]
async fn a_free_project_an_old_picture_and_an_empty_one_say_so() {
    let mut free = flows(&[]);
    free.projects[0].rules.preset = Preset::Off;
    let mut world = World::new();
    assert_eq!(world.run(&["tasks", "flow"], with(free)).await, 0);
    let text = world.out.text();
    assert!(text.contains("Checks: Off. Agents work freely"), "{text}");
    assert!(text.contains("No tasks yet"), "{text}");

    let mut old = flows(&with_tasks().tasks);
    old.problem = Some(Failure {
        code: "plane.unreachable".into(),
        message: "Plane does not answer".into(),
        why: "the address is not reached".into(),
        fix: "look at the server".into(),
    });
    old.projects[0].people.remove(0);
    let mut world = World::new();
    assert_eq!(world.run(&["tasks", "flow"], with(old)).await, 0);
    assert!(world.err.text().contains("This is from"));
    let text = world.out.text();
    assert!(text.contains("SHOP-3"));
    assert!(text.contains("No agent works on tasks here."), "{text}");
}

#[tokio::test]
async fn without_tasks_the_next_step_is_named_and_a_script_gets_the_reason() {
    let mut world = World::new();
    let state = daemon(with_roles(), vec![]);
    assert_eq!(world.run(&["tasks", "flow"], state).await, 0);
    assert!(world.out.text().contains("murmur plane connect"));

    let mut world = World::new();
    let line = ["tasks", "flow", "SHOP", "--json"];
    assert_eq!(world.run(&line, careful(with_tasks())).await, 0);
    let json = world.json();
    assert_eq!(
        json["projects"][0]["stages"][1]["tasks"][0]["key"],
        "SHOP-3"
    );
    assert_eq!(json["projects"][0]["rules"]["preset"], "light");
    assert_eq!(json["projects"][0]["stuck"][0]["why"], "longer");
}

#[tokio::test]
async fn rooms_and_sessions_point_to_the_list_of_rooms() {
    for typed in ["rooms", "sessions"] {
        let mut world = World::new();
        assert_eq!(world.alone(&[typed]).await, 2);
        let text = world.err.text();
        assert!(text.contains("did you mean `murmur room list`?"), "{text}");
    }
}
