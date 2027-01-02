//! How strictly murmur checks the work in a project.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use common::{shop::*, sync};
use murmur_engine::{Due, Engine, Look, Seen, due};
use murmur_proto::{
    Author, Change, Check, FlowRules, Held, Level, Mark, Preset, Refused, TaskAct, TaskId,
    TaskPlace, TaskState,
};

const HUMAN: Author = Author::Human;

fn now(engine: &Engine) -> Level {
    engine.room_settings().projects[0].level.clone()
}

fn own(checks: &[Check]) -> Level {
    Level {
        preset: Preset::Own,
        checks: checks.to_vec(),
    }
}

fn loosens(engine: &Engine, level_to: Level) -> bool {
    engine.outcome(&level(level_to)).unwrap().loosens
}

#[test]
fn a_new_project_is_normal_and_keeps_what_the_human_set_when_it_comes_back() {
    let (mut a, mut b) = shop();
    let (a, b) = (&mut a.engine, &mut b.engine);
    assert_eq!(now(a), Level::of(Preset::Normal));
    assert_eq!(now(b), Level::of(Preset::Normal));
    change(a, level(Level::of(Preset::Strict)));
    let agents = [agent(1, "one"), agent(2, "two"), agent(2, "eye")];
    for one in &agents {
        change(a, works(one.clone(), false));
    }
    assert!(a.room_settings().projects.is_empty());
    change(a, works(agents[1].clone(), true));
    sync(a, b);
    assert_eq!(now(b), Level::of(Preset::Strict));
}

#[test]
fn only_to_check_less_loosens() {
    let (mut a, _b) = shop();
    let a = &mut a.engine;
    for (from, to, expected) in [
        (Level::of(Preset::Light), Level::of(Preset::Normal), false),
        (Level::of(Preset::Normal), Level::of(Preset::Strict), false),
        (Level::of(Preset::Strict), Level::of(Preset::Normal), true),
        (Level::of(Preset::Normal), Level::of(Preset::Light), true),
        (Level::of(Preset::Light), Level::of(Preset::Off), true),
        (Level::of(Preset::Off), Level::of(Preset::Light), false),
        (Level::of(Preset::Off), own(&[Check::Order]), false),
        (Level::of(Preset::Light), own(&Check::ALL), false),
        // The same checks, but not every task needs a yes any more.
        (Level::of(Preset::Strict), own(&Check::ALL), true),
        (own(&Check::ALL), own(&[Check::Review]), true),
    ] {
        change(a, level(from.clone()));
        assert_eq!(now(a), from);
        assert_eq!(loosens(a, to.clone()), expected, "{from:?} to {to:?}");
    }
}

#[test]
fn machines_that_were_apart_agree_on_the_level() {
    let (mut a, mut b) = shop();
    let (a, b) = (&mut a.engine, &mut b.engine);
    change(a, level(Level::of(Preset::Off)));
    change(b, level(own(&[Check::Reminders, Check::Ready])));
    sync(a, b);
    assert_eq!(now(a), now(b));
    // In one form, whatever order they were typed in.
    let own = own(&[Check::Reminders, Check::Ready]).tidy();
    assert!([own, Level::of(Preset::Off)].contains(&now(a)));
}

#[test]
fn where_checks_are_off_any_agent_finishes_a_task_in_one_go() {
    let (mut a, mut b) = shop();
    let (a, b) = (&mut a.engine, &mut b.engine);
    change(a, level(Level::of(Preset::Off)));
    // One of somebody else, which the Human never allowed.
    a.set_plane(Some(listed(
        vec![item(1, TaskState::Later, "Kim")],
        vec![],
        1_000,
    )));
    b.set_plane(Some(listed(
        vec![item(1, TaskState::Later, "Kim")],
        vec![],
        1_000,
    )));
    sync(a, b);
    assert!(only(b).info.marks.is_empty());
    act(b, by("eye"), finish(&in_plane(1)));
    // It does not lead, and says nothing but a title.
    let TaskAct::New { mut draft, .. } = new("Receipts") else {
        panic!()
    };
    (draft.why, draft.done_when) = (String::new(), String::new());
    let new = TaskAct::New {
        team: None,
        project: None,
        draft,
        module: None,
        later: false,
    };
    let made = TaskId::New(act(b, by("two"), new.clone()));
    act(b, by("two"), finish(&made));
    sync(a, b);
    for engine in [&*a, &*b] {
        let tasks = engine.tasks();
        assert_eq!(tasks.len(), 2);
        assert!(tasks.iter().all(|task| task.info.state == TaskState::Done));
    }
    // With checks, the same is refused again.
    change(a, level(Level::of(Preset::Light)));
    sync(a, b);
    assert!(matches!(
        refused(b, by("two"), new),
        Refused::Held(Held::LeadOnly)
    ));
}

#[test]
fn where_checks_are_off_murmur_moves_no_task_and_what_belongs_to_the_human_stays() {
    let (mut a, mut b) = shop();
    let (a, b) = (&mut a.engine, &mut b.engine);
    let task = begun(a, b);
    let before = only(a);
    change(a, level(Level::of(Preset::Off)));
    sync(a, b);
    // Without checks it shows no times, and is the same in all else.
    let mut same = before;
    same.info.place = TaskPlace::default();
    assert_eq!(only(b), same);
    let (task_seen, seats) = b.open_tasks().remove(0);
    assert!(seats.rules.is_off());
    let gone = Seen {
        worker: None,
        reviewer: None,
        reviewers: vec![],
        barred: vec![],
        rules: seats.rules,
        language: Default::default(),
        is_sure: true,
        refused: true,
        missing: 0,
        back: 0,
        silent: 0,
    };
    assert_eq!(due(&task_seen, u64::MAX, &gone), []);
    // A task that the Human wrote is still theirs to write anew.
    let mine = TaskId::New(act(a, HUMAN, new("Invoices by e-mail")));
    let cancel = TaskAct::Cancel {
        task: mine,
        why: "x".into(),
    };
    let state = TaskState::ToDo;
    let who = &[murmur_proto::TaskPart::Human];
    assert_eq!(
        refused(a, by("one"), cancel),
        Refused::TaskNotAllowed { state, who }
    );
    let cancel = TaskAct::Cancel {
        task,
        why: "x".into(),
    };
    act(b, by("eye"), cancel);
}

#[test]
fn without_a_review_the_result_of_a_worker_counts_unless_the_human_finishes() {
    for (checks, expected) in [
        (&[Check::Ready][..], TaskState::Done),
        (&[Check::Ready, Check::YouFinish], TaskState::Review),
    ] {
        let (mut a, mut b) = shop();
        let (a, b) = (&mut a.engine, &mut b.engine);
        change(a, level(own(checks)));
        let task = begun(a, b);
        assert!(matches!(
            refused(b, by("eye"), finish(&task)),
            Refused::TaskNotAllowed { .. }
        ));
        act(b, by("two"), finish(&task));
        sync(a, b);
        assert_eq!(only(a).info.state, expected);
        if expected == TaskState::Review {
            let accept = TaskAct::Accept { task: task.clone() };
            refused(b, by("two"), accept.clone());
            act(a, HUMAN, accept);
        }
    }
}

#[test]
fn reminders_are_a_check_of_their_own() {
    let (mut a, mut b) = shop();
    let (a, b) = (&mut a.engine, &mut b.engine);
    begun(a, b);
    let task = only(b);
    let silent = |rules| {
        let seen = Seen {
            worker: Some(murmur_engine::AgentSeen {
                look: Look::Silent,
                since: 2_000,
                fits: true,
            }),
            reviewer: None,
            reviewers: vec![],
            barred: vec![],
            rules,
            language: Default::default(),
            is_sure: true,
            refused: false,
            missing: 1,
            back: 1,
            silent: 1,
        };
        due(&task, 3_000, &seen)
    };
    assert_eq!(silent(FlowRules::default()), [Due::Mark(Mark::Silent)]);
    let without = Level::default().with(Check::Reminders, false);
    let rules = FlowRules::new(&without, Default::default(), false);
    assert_eq!(silent(rules), []);
}

#[test]
fn a_level_is_only_for_a_project_of_the_room() {
    let (a, _b) = shop();
    let other = Change::Level {
        project: murmur_proto::PlaneId("other".into()),
        key: "PAY".into(),
        level: Level::of(Preset::Strict),
        first: false,
    };
    assert!(a.engine.preview(&other).is_err());
    assert!(a.engine.preview(&level(now(&a.engine))).is_err());
}
