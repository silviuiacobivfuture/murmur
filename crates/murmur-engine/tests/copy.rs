//! Two agents in the same folder, and the command that checks a project.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use std::path::Path;

use common::{shop::*, *};
use murmur_core::Policy;
use murmur_engine::{Engine, EngineError, Telling};
use murmur_proto::{
    Author, Change, EntryId, Held, Level, Preset, Refused, Scope, Sender, TaskAct, TaskId,
    TaskState,
};

const HUMAN: Author = Author::Human;

fn made(engine: &mut Engine, title: &str) -> TaskId {
    TaskId::New(act(engine, by("one"), new(title)))
}

fn begin(engine: &mut Engine, who: &str, task: &TaskId) -> Result<EntryId, EngineError> {
    let act = TaskAct::Begin { task: task.clone() };
    engine.act_alone(by(who), act, vec![], 1_000)
}

fn moves_to(engine: &mut Engine, folder: &str) {
    let name = Some("eye".parse().unwrap());
    engine
        .enable_agent("sc", name, None, Path::new(folder), 1_000)
        .unwrap();
}

#[test]
fn one_works_after_the_other_in_the_same_folder() {
    let (mut a, mut b) = shop();
    let (a, b) = (&mut a.engine, &mut b.engine);
    // `two` is in /b, and so is `eye` from now on.
    moves_to(b, "/b");
    let first = made(a, "Customers can pay by card");
    let second = made(a, "A receipt arrives by letter");
    act(a, by("one"), give(&first, agent(2, "two")));
    act(a, by("one"), give(&second, agent(2, "eye")));
    sync(a, b);
    begin(b, "two", &first).unwrap();
    let place = |engine: &Engine| {
        let mut tasks = engine.tasks().into_iter();
        let found = tasks.find(|task| task.id.as_ref() == Some(&second));
        found.unwrap().info.place.not_ready
    };
    assert_eq!(place(b).unwrap(), "two works in the same copy of the files");
    let refused = begin(b, "eye", &second);
    let is_same = matches!(
        &refused,
        Err(EngineError::Refused(Refused::Held(Held::SameCopy(who)))) if who.as_str() == "two"
    );
    assert!(is_same, "{refused:?}");
    // While that one waits for something, nobody has to wait for it.
    let wait = |what: &str| TaskAct::Wait {
        task: first.clone(),
        what: what.into(),
    };
    act(b, by("two"), wait("The bank"));
    assert_eq!(place(b), None);
    act(b, by("two"), wait(""));
    assert!(place(b).is_some());
    // Nor for one that is off, or that has a copy of its own.
    b.agent_offline("sb", 1_000).unwrap();
    assert_eq!(place(b), None);
    begin(b, "eye", &second).unwrap();
    assert_eq!(
        b.tasks()
            .iter()
            .filter(|one| one.info.state == TaskState::InWork)
            .count(),
        2
    );
}

/// Both were free to begin in the same moment, and both heard so.
#[test]
fn whoever_was_told_too_early_is_told_again() {
    let (mut a, mut b) = shop();
    let (a, b) = (&mut a.engine, &mut b.engine);
    moves_to(b, "/b");
    let beta = Scope::Machine("beta".parse().unwrap());
    b.set_policy(&beta, Some(Policy::Auto), 1_000).unwrap();
    let first = made(a, "Customers can pay by card");
    let second = made(a, "A receipt arrives by letter");
    for (task, who) in [(&first, "two"), (&second, "eye")] {
        let to = Telling {
            from: Sender::Agent("one".parse().unwrap()),
            to: format!("{who}@beta").parse().unwrap(),
            text: "Yours".into(),
        };
        let give = give(task, agent(2, who));
        a.act_alone(by("one"), give, vec![to], 1_000).unwrap();
    }
    sync(a, b);
    let read = |engine: &mut Engine, session: &str| {
        let items = engine.ready(session, false).unwrap();
        items.iter().map(|item| item.id).collect::<Vec<_>>()
    };
    let (one, other) = (read(b, "sb"), read(b, "sc"));
    assert_eq!((one.len(), other.len()), (1, 1));
    b.delivered("sb", &one, 1_000).unwrap();
    b.delivered("sc", &other, 1_000).unwrap();
    // The first has begun, so the second waits.
    assert!(!b.was_told_too_early(&first) && !b.was_told_too_early(&second));
    act(b, by("two"), finish(&first));
    assert!(b.was_told_too_early(&second));
}

#[test]
fn a_folder_of_its_own_and_no_checks_hold_nobody() {
    for is_off in [true, false] {
        let (mut a, mut b) = shop();
        let (a, b) = (&mut a.engine, &mut b.engine);
        if is_off {
            moves_to(b, "/b");
            change(a, level(Level::of(Preset::Off)));
        }
        let first = made(a, "Customers can pay by card");
        let second = made(a, "A receipt arrives by letter");
        act(a, HUMAN, give(&first, agent(2, "two")));
        act(a, HUMAN, give(&second, agent(2, "eye")));
        sync(a, b);
        begin(b, "two", &first).unwrap();
        begin(b, "eye", &second).unwrap();
    }
}

#[test]
fn the_command_of_a_project_needs_the_human_and_reaches_every_machine() {
    let (mut a, mut b) = shop();
    let (a, b) = (&mut a.engine, &mut b.engine);
    let set = |command: Option<&str>| Change::Program {
        project: project(),
        key: "SHOP".into(),
        command: command.map(Into::into),
    };
    let now = |engine: &Engine| engine.room_settings().projects[0].program.clone();
    assert_eq!(now(a), None);
    // It makes agents run something, and without it less is checked.
    assert!(a.outcome(&set(Some("make check"))).unwrap().loosens);
    change(a, set(Some(" scripts/check.sh ")));
    sync(a, b);
    assert_eq!(now(b).as_deref(), Some("scripts/check.sh"));
    assert!(b.outcome(&set(None)).unwrap().loosens);
    for wrong in ["a\nb".to_owned(), "x".repeat(201)] {
        assert!(
            b.outcome(&set(Some(&wrong))).is_err()
                || b.ask_change(HUMAN, set(Some(&wrong)), "w", 1_000).is_err()
        );
    }
    // An agent can ask for it, and nothing changes before the yes.
    b.ask_change(by("two"), set(Some("make check")), "It is faster", 1_000)
        .unwrap();
    assert_eq!(now(b).as_deref(), Some("scripts/check.sh"));
    change(b, set(None));
    sync(a, b);
    assert_eq!(now(a), None);
}
