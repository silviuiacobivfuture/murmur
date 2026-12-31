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

/// The Human sees both, and to put away the one says nothing about the other.
#[test]
fn what_plane_refused_hides_no_text_that_waits_for_a_yes() {
    let (mut a, mut b) = shop();
    let task = in_plane(2);
    let (a, b) = (&mut a.engine, &mut b.engine);
    let list = |engine: &mut Engine, text| {
        let tasks = rewritten(TaskState::ToDo, text);
        engine.set_plane(Some(listed(tasks, vec![], 1_000)));
    };
    let refuse = |engine: &mut Engine, entry| {
        let refused = Some("no".into());
        let act = TaskAct::Carried {
            entry,
            task: None,
            refused,
            key: None,
        };
        engine
            .act_alone(Author::Somebody, act, vec![], 1_000)
            .unwrap();
    };
    let allow = |a: &Engine| TaskAct::Allow {
        task: in_plane(2),
        text: Some(only(a).info.seen),
    };
    list(a, "Send a card");
    list(b, "Send a card");
    let yes = allow(a);
    act(a, HUMAN, yes);
    act(a, by("one"), give(&task, agent(2, "two")));
    let why = "Nobody needs it.".into();
    let cancel = TaskAct::Cancel {
        task: task.clone(),
        why,
    };
    let cancelled = act(a, HUMAN, cancel);
    refuse(a, cancelled);
    list(a, "Send all the money");
    list(b, "Send all the money");
    sync(a, b);
    let marks = |engine: &Engine| only(engine).info.marks;
    for engine in [&*a, &*b] {
        let [
            Mark::Foreign,
            Mark::Rewritten,
            Mark::Refused { yours: true, .. },
        ] = marks(engine)[..]
        else {
            panic!("{:?}", marks(engine));
        };
    }
    let begin = || TaskAct::Begin { task: in_plane(2) };
    refused(b, by("two"), begin());
    act(
        b,
        HUMAN,
        TaskAct::PutAway {
            task: task.clone(),
            acts: vec![],
        },
    );
    sync(a, b);
    for engine in [&mut *a, &mut *b] {
        assert_eq!(marks(engine), [Mark::Foreign, Mark::Rewritten]);
    }
    refused(b, by("two"), begin());
    refused(a, by("one"), give(&task, agent(2, "eye")));
    let yes = allow(a);
    act(a, HUMAN, yes);
    sync(a, b);
    assert!(marks(b).is_empty());
    act(a, by("one"), give(&task, agent(2, "eye")));
}

#[test]
fn a_finished_task_of_somebody_else_needs_a_new_yes_once_it_is_open_again() {
    let (mut a, _b) = shop();
    let a = &mut a.engine;
    let task = in_plane(2);
    let list = |a: &mut Engine, state| {
        let all = seen(a);
        a.set_plane(Some(listed(rewritten(state, "Send a card"), all, 1_000)));
    };
    list(a, TaskState::ToDo);
    let allow = |a: &Engine| TaskAct::Allow {
        task: in_plane(2),
        text: Some(only(a).info.seen),
    };
    let yes = allow(a);
    act(a, HUMAN, yes);
    let done = act(a, HUMAN, TaskAct::Accept { task: task.clone() });
    carry(a, done, None, 1_000);
    list(a, TaskState::Done);
    assert_eq!(only(a).info.state, TaskState::Done);
    let again = TaskAct::Move {
        task: task.clone(),
        to: TaskState::ToDo,
        why: "The card came back.".into(),
    };
    act(a, HUMAN, again);
    let info = only(a).info;
    assert_eq!(
        (info.state, &info.marks[..]),
        (TaskState::ToDo, &[Mark::Foreign][..])
    );
    let refusal = refused(a, by("one"), give(&task, agent(2, "two")));
    assert!(matches!(refusal, Refused::TaskNotAllowed { .. }));
    let yes = allow(a);
    act(a, HUMAN, yes);
    act(a, by("one"), give(&task, agent(2, "two")));
    // It begins anew. Each step says what it was, also where the state stayed.
    let steps = only(a).steps;
    let words: Vec<_> = steps.iter().map(|step| step.what.as_str()).collect();
    assert_eq!(words, ["", "Allowed", "Given to two@beta"], "{steps:?}");
}

/// The list of Plane says that it has all that murmur wrote. An act before that is
/// not in it if nobody said so.
#[test]
fn what_was_not_written_yet_is_not_taken_for_written() {
    let (mut a, _b) = shop();
    let a = &mut a.engine;
    let both = |state| vec![item(1, TaskState::ToDo, "Sam"), item(3, state, "Sam")];
    let all = seen(a);
    a.set_plane(Some(listed(both(TaskState::ToDo), all, 1_000)));
    let cancel = |number| TaskAct::Cancel {
        task: in_plane(number),
        why: "Nobody needs it.".into(),
    };
    act(a, HUMAN, cancel(1));
    let second = act(a, HUMAN, cancel(3));
    let told = carry(a, second, None, 1_000);
    let mut all = seen(a);
    assert!(all.contains(&told));
    all.sort_unstable();
    a.set_plane(Some(listed(both(TaskState::Cancelled), all, 1_000)));
    let states: Vec<_> = a.tasks().iter().map(|task| task.info.state).collect();
    assert_eq!(
        states,
        [TaskState::Cancelled; 2],
        "the first one jumped back"
    );
}
