//! One check of one task, on, off or passed once. Only the Human says so.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use common::{shop::*, sync};
use murmur_engine::Engine;
use murmur_proto::{
    Author, Check, GateSet, Planned, Refused, Task, TaskAct, TaskId, TaskPart, TaskPlan, TaskState,
};

fn gate(task: &TaskId, check: Check, set: Option<GateSet>) -> TaskAct {
    TaskAct::Gate {
        task: task.clone(),
        check,
        set,
    }
}

fn of(engine: &Engine, task: &TaskId) -> Task {
    let id = engine.present_id(task);
    let mut all = engine.tasks().into_iter();
    all.find(|one| one.id.as_ref() == Some(&id)).unwrap()
}

#[test]
fn a_task_that_passes_the_review_once_is_done_when_its_worker_finishes() {
    let (mut a, mut b) = shop();
    let (a, b) = (&mut a.engine, &mut b.engine);
    let task = begun(a, b);
    act(
        a,
        Author::Human,
        gate(&task, Check::Review, Some(GateSet::Once)),
    );
    sync(a, b);
    act(b, by("two"), finish(&task));
    sync(a, b);
    for engine in [&*a, &*b] {
        let one = of(engine, &task);
        assert_eq!(one.info.state, TaskState::Done);
        assert_eq!(one.info.place.gates, [], "it was used");
    }
    // Opened again, it has the checks of its project.
    let again = TaskAct::Move {
        task: task.clone(),
        to: TaskState::ToDo,
        why: "Once more".into(),
    };
    act(a, Author::Human, again);
    assert!(
        a.room_settings()
            .rules_at(&of(a, &task).info)
            .has(Check::Review)
    );
}

#[test]
fn no_agent_changes_a_check_in_any_state() {
    let (mut a, mut b) = shop();
    let (a, b) = (&mut a.engine, &mut b.engine);
    let task = begun(a, b);
    for check in Check::ALL {
        for set in [Some(GateSet::Off), Some(GateSet::Once), None] {
            for who in ["one", "two", "eye"] {
                let engine = if who == "one" { &mut *a } else { &mut *b };
                let refused = refused(engine, by(who), gate(&task, check, set));
                let only_human = matches!(
                    refused,
                    Refused::TaskNotAllowed { who, .. } if who == [TaskPart::Human]
                );
                let is_past = matches!(refused, Refused::Gate(_));
                assert!(only_human || is_past, "{check:?} {set:?}: {refused:?}");
            }
        }
    }
    assert_eq!(of(a, &task).info.place.gates, []);
}

#[test]
fn a_check_that_a_task_is_past_cannot_be_passed() {
    let (mut a, mut b) = shop();
    let (a, b) = (&mut a.engine, &mut b.engine);
    let task = begun(a, b);
    let late = gate(&task, Check::Order, Some(GateSet::Off));
    assert!(matches!(refused(a, Author::Human, late), Refused::Gate(_)));
    act(b, by("two"), finish(&task));
    sync(a, b);
    let late = gate(&task, Check::Program, Some(GateSet::Once));
    assert!(matches!(refused(a, Author::Human, late), Refused::Gate(_)));
    act(
        a,
        Author::Human,
        gate(&task, Check::YouFinish, Some(GateSet::On)),
    );
    sync(a, b);
    assert!(
        b.room_settings()
            .rules_at(&of(b, &task).info)
            .has(Check::YouFinish)
    );
}

#[test]
fn a_task_that_comes_to_a_goal_later_has_its_checks() {
    let (mut a, _b) = shop();
    let a = &mut a.engine;
    let goal = TaskPlan {
        goal: true,
        ..TaskPlan::default()
    };
    let title = "Customers buy without calling us";
    let goal = a
        .plan_task(&by("one"), Planned::New(new(title)), goal, false, 1_000)
        .unwrap();
    let off = gate(&goal, Check::Review, Some(GateSet::Off));
    act(a, Author::Human, off);
    let part = TaskPlan {
        part_of: Some(goal),
        ..TaskPlan::default()
    };
    let title = "Customers can pay by card";
    let part = a
        .plan_task(&by("one"), Planned::New(new(title)), part, false, 1_000)
        .unwrap();
    let gates = of(a, &part).info.place.gates;
    assert_eq!(gates.len(), 1);
    assert_eq!(
        (gates[0].check, gates[0].set),
        (Check::Review, GateSet::Off)
    );
}
