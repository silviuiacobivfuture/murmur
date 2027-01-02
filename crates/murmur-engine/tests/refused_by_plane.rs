//! What Plane did not take: whoever did it can learn it on every machine, until it
//! was tried again or put away.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use common::{shop::*, *};
use murmur_engine::Engine;
use murmur_proto::{Author, EntryId, Mark, PlaneLack, Refused, TaskAct, TaskId, TaskState};

const HUMAN: Author = Author::Human;
const WHY: &str = "the server said no";

/// As the machine that asks Plane notes it.
fn refuse(engine: &mut Engine, entry: EntryId) {
    let act = TaskAct::Carried {
        entry,
        task: None,
        refused: Some(WHY.into()),
        key: None,
    };
    engine
        .act_alone(Author::Somebody, act, vec![], 1_000)
        .unwrap();
}

fn cancel(task: &TaskId) -> TaskAct {
    TaskAct::Cancel {
        task: task.clone(),
        why: "Nobody needs it.".into(),
    }
}

fn put_away(task: &TaskId) -> TaskAct {
    TaskAct::PutAway {
        task: task.clone(),
        acts: vec![],
    }
}

fn marks(engine: &Engine) -> Vec<Mark> {
    let task = only(engine);
    let is_refused = |mark: &Mark| matches!(mark, Mark::Refused { .. });
    task.info.marks.into_iter().filter(is_refused).collect()
}

fn yours(what: &str, unmade: bool) -> Vec<Mark> {
    vec![Mark::Refused {
        what: format!("It could not be {what} in Plane, since {WHY}."),
        by: None,
        yours: true,
        unmade,
    }]
}

/// Two machines, and a task that Plane has.
fn listed_one() -> (Machine, Machine, TaskId) {
    let (mut a, mut b) = shop();
    for engine in [&mut a.engine, &mut b.engine] {
        let seen = seen(engine);
        let list = listed(vec![item(1, TaskState::ToDo, "Sam")], seen, 1_000);
        engine.set_plane(Some(list));
    }
    (a, b, in_plane(1))
}

#[test]
fn what_the_human_did_in_vain_shows_until_it_is_put_away() {
    let (mut a, mut b, task) = listed_one();
    let (a, b) = (&mut a.engine, &mut b.engine);
    let act_id = act(a, HUMAN, cancel(&task));
    assert_eq!(marks(a), []);
    refuse(a, act_id);
    sync(a, b);
    for engine in [&*a, &*b] {
        assert_eq!(only(engine).info.state, TaskState::ToDo);
        assert_eq!(marks(engine), yours("cancelled", false));
        assert_eq!(engine.unmet()[0].act, act_id);
    }
    // An agent cannot hide it from the Human.
    let refusal = refused(b, by("two"), put_away(&task));
    assert!(matches!(refusal, Refused::TaskNotAllowed { .. }));
    act(b, HUMAN, put_away(&task));
    sync(a, b);
    for engine in [&*a, &*b] {
        assert_eq!((marks(engine), engine.unmet()), (vec![], vec![]));
        assert_eq!(engine.unsent(), [], "Plane has nothing to do with it");
    }
    let refusal = refused(a, HUMAN, put_away(&task));
    assert!(matches!(refusal, Refused::TaskChanged(_)), "{refusal:?}");
}

#[test]
fn trying_it_again_ends_it_and_a_new_no_begins_it_anew() {
    let (mut a, _, task) = listed_one();
    let a = &mut a.engine;
    let first = act(a, HUMAN, cancel(&task));
    refuse(a, first);
    // Something else does not mean that anybody read it.
    let wait = TaskAct::Wait {
        task: task.clone(),
        what: "the bank".into(),
    };
    act(a, HUMAN, wait);
    assert_eq!(marks(a).len(), 1);
    let second = act(a, HUMAN, cancel(&task));
    assert_eq!(marks(a), []);
    refuse(a, second);
    let unmet: Vec<_> = a.unmet().into_iter().map(|one| one.act).collect();
    assert_eq!(unmet, [second]);
    let third = act(a, HUMAN, cancel(&task));
    carry(a, third, None, 1_000);
    assert_eq!(marks(a), []);
    assert_eq!(only(a).info.state, TaskState::Cancelled);
}

/// Somebody puts away what they saw. What is refused in the meantime they did not.
#[test]
fn what_is_refused_later_is_not_put_away_before() {
    let (mut a, mut b, task) = listed_one();
    let (a, b) = (&mut a.engine, &mut b.engine);
    let first = act(a, HUMAN, cancel(&task));
    refuse(a, first);
    sync(a, b);
    let accept = TaskAct::Accept { task: task.clone() };
    let second = act(a, HUMAN, accept);
    refuse(a, second);
    act(b, HUMAN, put_away(&task));
    sync(a, b);
    for engine in [&*a, &*b] {
        assert_eq!(marks(engine), yours("finished", false));
    }
}

#[test]
fn a_task_that_plane_never_took_is_shown_and_can_only_be_put_away() {
    let (mut a, mut b) = shop();
    let (a, b) = (&mut a.engine, &mut b.engine);
    let made = act(a, HUMAN, new("Customers can pay by card"));
    let task = TaskId::New(made);
    let given = act(a, HUMAN, give(&task, agent(2, "two")));
    refuse(a, made);
    sync(a, b);
    for engine in [&mut *a, &mut *b] {
        let now = only(engine);
        assert_eq!(now.info.title, "Customers can pay by card");
        assert!(!now.info.state.is_open(), "nobody can work on it");
        assert_eq!(marks(engine), yours("created", true));
        assert_eq!(engine.unsent(), []);
        let refusal = refused(engine, HUMAN, cancel(&task));
        assert!(matches!(refusal, Refused::TaskChanged(_)), "{refusal:?}");
    }
    // Its message may still arrive, and begins nothing.
    let begin = TaskAct::Begin { task: task.clone() };
    assert!(b.act_alone(by("two"), begin, vec![], 1_000).is_err());
    assert!(a.unmet().iter().all(|one| one.act != given));
    act(a, HUMAN, put_away(&task));
    sync(a, b);
    assert_eq!((a.tasks(), b.tasks()), (vec![], vec![]));
}

#[test]
fn an_agent_finds_its_own_under_its_new_name_too() {
    let (mut a, mut b) = shop();
    let (a, b) = (&mut a.engine, &mut b.engine);
    let task = begun(a, b);
    for (id, _) in a.unsent() {
        let made = (TaskId::New(id) == task).then(|| in_plane(1));
        carry(a, id, made, 1_000);
    }
    sync(a, b);
    let finished = act(b, by("two"), finish(&task));
    sync(a, b);
    refuse(a, finished);
    sync(a, b);
    let [one] = &b.unmet()[..] else {
        panic!("{:?}", b.unmet());
    };
    assert_eq!(one.by.as_ref().unwrap().to_string(), "two@beta");
    assert_eq!(one.task.state, TaskState::InWork);
    assert!(!one.is_murmurs && !one.is_unmade);
    let [Mark::Refused { yours, by, .. }] = &marks(b)[..] else {
        panic!("{:?}", marks(b));
    };
    assert_eq!((*yours, by), (false, &one.by));
    b.rename_agent(&"two@beta".parse().unwrap(), "pay".parse().ok(), 1_000)
        .unwrap();
    sync(a, b);
    assert_eq!(a.unmet()[0].by.as_ref().unwrap().to_string(), "pay@beta");
}

/// Whatever Plane has no place for is refused before anybody is told that it worked.
#[test]
fn a_state_that_the_project_lacks_is_refused_at_once() {
    let (mut a, _, task) = listed_one();
    let a = &mut a.engine;
    let mut list = listed(vec![item(1, TaskState::ToDo, "Sam")], seen(a), 1_000);
    list.lacks = vec![PlaneLack {
        project: project(),
        name: "Shop".into(),
        states: vec![TaskState::InWork, TaskState::Cancelled],
        off: Vec::new(),
    }];
    a.set_plane(Some(list));
    let before = a.versions().seen(a.id());
    for (what, state) in [
        (cancel(&task), TaskState::Cancelled),
        // Its worker could never begin.
        (give(&task, agent(2, "two")), TaskState::InWork),
    ] {
        let project = "Shop".to_owned();
        let refusal = refused(a, HUMAN, what);
        assert_eq!(refusal, Refused::PlaneState { project, state });
    }
    assert_eq!(a.versions().seen(a.id()), before, "nothing is noted");
    act(a, HUMAN, TaskAct::Accept { task });
}

/// Else it would write the same act with every look.
#[test]
fn murmur_does_not_repeat_at_once_what_plane_refused() {
    let (mut a, _, task) = listed_one();
    let a = &mut a.engine;
    let stop = || TaskAct::Stop {
        task: task.clone(),
        why: "its agent is away".into(),
    };
    let first = a.act_alone(by("one"), stop(), vec![], 1_000).unwrap();
    refuse(a, first);
    assert!(a.act_alone(by("one"), stop(), vec![], 2_000).is_err());
    // The Human can.
    let hour = 60 * 60 * 1_000;
    a.act_alone(by("one"), stop(), vec![], 2_000 + hour)
        .unwrap();
}
