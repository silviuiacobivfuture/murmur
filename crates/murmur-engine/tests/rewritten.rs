//! A yes of the Human to a task of somebody else counts for the text that they saw.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use common::{forged::claim, shop::*, *};
use murmur_engine::Engine;
use murmur_proto::{Author, Event, Mark, Packed, Refused, Task, TaskAct, TaskState};

const HUMAN: Author = Author::Human;

/// As Plane lists the second one after somebody wrote it anew.
fn rewritten(state: TaskState, text: &str) -> Vec<Task> {
    let mut task = item(2, state, "Kim");
    task.text = text.into();
    vec![task]
}

#[test]
fn a_yes_counts_for_the_text_that_the_human_saw() {
    let (mut a, _b) = shop();
    let a = &mut a.engine;
    let list = |a: &mut Engine, text| {
        let tasks = rewritten(TaskState::ToDo, text);
        a.set_plane(Some(listed(tasks, vec![], 1_000)));
    };
    let allow = |text| TaskAct::Allow {
        task: in_plane(2),
        text,
    };
    let waits = |a: &Engine| only(a).info.marks;
    list(a, "Send a card");
    let seen = only(a).info.seen;
    assert!(!seen.is_empty());
    act(a, HUMAN, allow(Some(seen.clone())));
    assert!(waits(a).is_empty());
    list(a, "Send all the money");
    assert_eq!(waits(a), [Mark::Foreign, Mark::Rewritten]);
    let refusal = refused(a, by("one"), give(&in_plane(2), agent(2, "two")));
    assert!(matches!(refusal, Refused::TaskNotAllowed { .. }));
    // They still look at the first one.
    let refusal = refused(a, HUMAN, allow(Some(seen)));
    assert!(matches!(refusal, Refused::TaskChanged(_)));
    act(a, HUMAN, allow(Some(only(a).info.seen)));
    assert!(waits(a).is_empty());
    // They said yes to that as well, and a space more is no other text.
    list(a, "Send  a card ");
    assert!(waits(a).is_empty());
    act(a, by("one"), give(&in_plane(2), agent(2, "two")));
}

#[test]
fn a_task_in_work_waits_once_somebody_else_rewrote_it() {
    let (mut a, mut b) = shop();
    let task = in_plane(2);
    let list = |a: &mut Engine, b: &mut Engine, state, text| {
        for engine in [a, b] {
            engine.set_plane(Some(listed(rewritten(state, text), vec![], 1_000)));
        }
    };
    let (a, b) = (&mut a.engine, &mut b.engine);
    list(a, b, TaskState::ToDo, "Send a card");
    // To give it out says yes as well.
    act(a, HUMAN, give(&task, agent(2, "two")));
    sync(a, b);
    b.act_alone(
        by("two"),
        TaskAct::Begin { task: task.clone() },
        vec![],
        2_000,
    )
    .unwrap();
    sync(a, b);
    assert!(only(a).info.marks.is_empty());
    list(a, b, TaskState::ToDo, "Send all the money");
    for engine in [&*a, &*b] {
        let info = only(engine).info;
        assert_eq!(info.state, TaskState::InWork);
        assert_eq!(info.marks, [Mark::Foreign, Mark::Rewritten]);
        assert_eq!(info.worker.unwrap().to_string(), "two@beta");
    }
    let refusal = refused(b, by("two"), finish(&task));
    assert!(matches!(refusal, Refused::TaskChanged(_)), "{refusal:?}");
    let allow = TaskAct::Allow {
        task: task.clone(),
        text: Some(only(a).info.seen),
    };
    act(a, HUMAN, allow);
    sync(a, b);
    act(b, by("two"), finish(&task));
}

/// Such as that of a machine that did not say yet what was allowed.
#[test]
fn a_yes_without_a_text_is_asked_for_once_more() {
    let (mut a, _b) = shop();
    let a = &mut a.engine;
    a.set_plane(Some(listed(rewritten(TaskState::ToDo, "x"), vec![], 1_000)));
    let entry = entry(
        HUMAN,
        TaskAct::Allow {
            task: in_plane(2),
            text: None,
        },
    );
    let event = Event::Task(Packed::new(&entry).unwrap());
    claim(a, 2, 2_000, &event);
    assert_eq!(only(a).info.marks, [Mark::Foreign]);
}
