//! Tasks that were written while machines had different versions of murmur.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;
#[path = "common/desk.rs"]
mod desk;

use common::shop::{act, agent, by, change, give, member, new, project, tasks};
use desk::*;
use murmur_engine::{Engine, Retention};
use murmur_proto::{Change, TaskId, TaskState};

const YEAR: u64 = 365 * 24 * 60 * 60 * 1000;

/// `one` leads, and `two` works.
fn with_team() -> (Desk, Desk) {
    let (mut a, mut b) = both();
    change(a.get(), member(agent(1, "one"), true));
    change(a.get(), member(agent(2, "two"), true));
    let project = Change::Project {
        team: "shop".parse().unwrap(),
        project: project(),
        key: "SHOP".into(),
        on: true,
        review: None,
    };
    change(a.get(), project);
    change(a.get(), tasks(true));
    meet((&mut a, Some(OLD)), (&mut b, Some(OLD)), 1_000);
    (a, b)
}

/// Deletes whatever may be deleted.
fn clean(engine: &mut Engine, now: u64) {
    let nothing = Retention {
        messages: Some(0),
        clips: Some(0),
        bytes: Some(0),
    };
    engine.set_retention(nothing, now).unwrap();
    while engine.clean(now).unwrap() {}
}

#[test]
fn a_task_that_waits_for_a_version_is_not_cleaned_away() {
    let (mut a, mut b) = with_team();
    a.run(Some(NEW));
    let id = act(a.get(), by("one"), new("Customers can pay by card"));
    let task = TaskId::New(id);
    act(a.get(), by("one"), give(&task, agent(2, "two")));
    assert!(is_later(a.get(), id));
    meet((&mut a, Some(NEW)), (&mut b, Some(OLD)), 1_000);
    assert_eq!(a.get().tasks().len(), 1, "its own machine knows it");
    assert!(b.get().tasks().is_empty(), "it does not count yet");

    clean(a.get(), YEAR);
    clean(b.get(), YEAR);
    // Also after a start, when everything is read again.
    b.run(Some(OLD));
    clean(b.get(), YEAR + 1);
    b.run(Some(NEW));
    a.run(Some(NEW));
    meet((&mut a, Some(NEW)), (&mut b, Some(NEW)), YEAR + 2);
    for desk in [&mut a, &mut b] {
        let found = desk.get().tasks();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].info.state, TaskState::ToDo);
        assert_eq!(
            found[0].info.worker.as_ref().unwrap().to_string(),
            "two@beta"
        );
    }
    // Now they are entries like all others, and stay while the task is open.
    clean(b.get(), 2 * YEAR);
    assert_eq!(b.get().tasks().len(), 1);
}
