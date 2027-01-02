//! When agents write and when they test, and where the time of a task goes.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use common::{shop::*, sync};
use murmur_engine::{Engine, EngineError, next_phase, pace_now};
use murmur_proto::{
    Author, Change, Held, Level, Mark, PaceRule, Preset, ProjectPace, Refused, SpentOn, Task,
    TaskAct, TaskId, TaskPart, TaskState, WorkPhase,
};

const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";
const HOUR: u64 = 3_600_000;

fn pace(phase: Option<WorkPhase>, rule: Option<PaceRule>) -> Change {
    Change::Pace {
        project: project(),
        key: "SHOP".into(),
        phase,
        rule,
        murmur: false,
    }
}

fn now(engine: &Engine) -> ProjectPace {
    let mut paces = engine.room_settings().paces;
    assert_eq!(paces.len(), 1);
    pace_now(paces.remove(0), &engine.tasks())
}

fn written(task: &TaskId) -> TaskAct {
    TaskAct::Written {
        task: task.clone(),
        what: "All of it is there. Test the sum.".into(),
        commit: Some(COMMIT.into()),
    }
}

fn ran(task: &TaskId, command: &str, commit: &str) -> TaskAct {
    TaskAct::Ran {
        task: task.clone(),
        command: command.into(),
        commit: commit.into(),
        passed: true,
        seen: false,
    }
}

fn of(engine: &Engine, task: &TaskId) -> Task {
    let id = engine.present_id(task);
    let mut all = engine.tasks().into_iter();
    all.find(|one| one.id.as_ref() == Some(&id)).unwrap()
}

/// Another task of `two`, which it tries to begin.
fn next(a: &mut Engine, b: &mut Engine, title: &str) -> (TaskId, Result<(), EngineError>) {
    let task = TaskId::New(act(a, by("one"), new(title)));
    act(a, by("one"), give(&task, agent(2, "two")));
    sync(a, b);
    let begin = TaskAct::Begin { task: task.clone() };
    let begun = b.act_alone(by("two"), begin, vec![], 1_000).map(|_| ());
    sync(a, b);
    (task, begun)
}

#[test]
fn whoever_wrote_a_task_begins_the_next_one_and_both_stay_in_work() {
    let (mut a, mut b) = shop();
    let (a, b) = (&mut a.engine, &mut b.engine);
    let first = begun(a, b);
    let (second, refused) = next(a, b, "A receipt arrives by letter");
    assert!(matches!(
        refused,
        Err(EngineError::Refused(Refused::TaskBusy { .. }))
    ));
    act(b, by("two"), written(&first));
    let begin = TaskAct::Begin {
        task: second.clone(),
    };
    b.act_alone(by("two"), begin, vec![], 1_000).unwrap();
    sync(a, b);
    for engine in [&*a, &*b] {
        let one = of(engine, &first);
        assert_eq!(one.info.state, TaskState::InWork);
        let time = &one.info.place.time;
        assert_eq!(time.commit.as_deref(), Some(COMMIT));
        assert!(time.written.is_some());
        assert_eq!(one.steps.last().unwrap().what, "Written, not tested");
        let pace = now(engine);
        assert_eq!((pace.writing.len(), pace.written.len()), (1, 1));
        assert_eq!(
            pace.may_test(&"two@beta".parse().unwrap()),
            murmur_proto::MayTest::Yes
        );
    }
    // It is finished as always, and then nothing is left to test.
    act(b, by("two"), finish(&first));
    assert_eq!(of(b, &first).info.place.time.written, None);
}

#[test]
fn only_its_worker_says_that_a_task_is_written() {
    let (mut a, mut b) = shop();
    let (a, b) = (&mut a.engine, &mut b.engine);
    let task = begun(a, b);
    for (engine, who) in [
        (&mut *a, by("one")),
        (&mut *a, Author::Human),
        (&mut *b, by("eye")),
    ] {
        let refused = refused(engine, who.clone(), written(&task));
        assert!(
            matches!(refused, Refused::TaskNotAllowed { .. }),
            "{who:?}: {refused:?}"
        );
    }
    // A machine that does not keep to the rules writes it all the same.
    let who = by("eye");
    assert!(
        b.act(who, ran(&task, "test", COMMIT), None, true, 1_000)
            .is_err()
    );
}

#[test]
fn an_agent_sets_no_time_unless_it_leads() {
    let (mut a, mut b) = shop();
    let (a, b) = (&mut a.engine, &mut b.engine);
    let task = begun(a, b);
    let time = |due, expect| TaskAct::Time {
        task: task.clone(),
        due,
        expect,
    };
    let late = refused(b, by("two"), time(Some(5), None));
    assert!(matches!(late, Refused::TaskNotAllowed { .. }), "{late:?}");
    act(a, by("one"), time(Some(90 * HOUR), Some(2 * HOUR)));
    act(a, Author::Human, time(None, Some(3 * HOUR)));
    sync(a, b);
    let held = of(b, &task).info.place.time;
    assert_eq!((held.due, held.expect), (Some(90 * HOUR), Some(3 * HOUR)));
    act(a, by("one"), time(Some(0), None));
    let held = of(a, &task).info.place.time;
    assert_eq!((held.due, held.expect), (None, Some(3 * HOUR)));
    for (due, expect) in [(None, None), (None, Some(u64::MAX))] {
        let wrong = refused(a, by("one"), time(due, expect));
        assert!(matches!(wrong, Refused::TaskForm(_)), "{wrong:?}");
    }
}

#[test]
fn in_the_test_phase_no_new_task_begins_and_after_it_murmur_gives_it_again() {
    let (mut a, mut b) = shop();
    let (a, b) = (&mut a.engine, &mut b.engine);
    let first = begun(a, b);
    act(b, by("two"), written(&first));
    sync(a, b);
    change(a, pace(Some(WorkPhase::Test), None));
    sync(a, b);
    let (second, begun) = next(a, b, "A receipt arrives by letter");
    assert!(
        matches!(
            begun,
            Err(EngineError::Refused(Refused::Held(Held::TestPhase(_))))
        ),
        "{begun:?}"
    );
    assert!(of(a, &second).info.place.not_ready.is_some());
    let pace = now(b);
    assert_eq!(pace.turns, ["two@beta".parse().unwrap()]);
    change(a, self::pace(Some(WorkPhase::Write), None));
    assert_eq!(of(a, &second).info.place.not_ready, None);
}

#[test]
fn no_more_agents_write_than_the_human_wants() {
    let (mut a, mut b) = shop();
    let (a, b) = (&mut a.engine, &mut b.engine);
    let rule = PaceRule {
        writers: 1,
        ..PaceRule::default()
    };
    change(a, pace(None, Some(rule)));
    begun(a, b);
    let task = TaskId::New(act(a, by("one"), new("A receipt arrives by letter")));
    act(a, by("one"), give(&task, agent(2, "eye")));
    assert!(
        of(a, &task)
            .info
            .place
            .not_ready
            .unwrap()
            .contains("1 agents write")
    );
    // Without the rule nothing holds it.
    let rule = PaceRule { on: false, ..rule };
    change(a, pace(None, Some(rule)));
    assert_eq!(of(a, &task).info.place.not_ready, None);
}

#[test]
fn a_rule_that_stops_all_work_is_refused() {
    let (mut a, _b) = shop();
    let rule = PaceRule {
        writers: 0,
        ..PaceRule::default()
    };
    let refused = a
        .engine
        .ask_change(Author::Human, pace(None, Some(rule)), "x", 1_000);
    assert!(matches!(
        refused,
        Err(EngineError::Refused(Refused::Pace(_)))
    ));
    // Where nothing is checked there are no phases.
    change(&mut a.engine, level(Level::of(Preset::Off)));
    assert!(a.engine.room_settings().paces.is_empty());
}

#[test]
fn machines_that_were_apart_agree_on_the_phase() {
    let (mut a, mut b) = shop();
    let (a, b) = (&mut a.engine, &mut b.engine);
    change(a, pace(Some(WorkPhase::Test), None));
    let rule = PaceRule {
        testers: 4,
        ..PaceRule::default()
    };
    change(b, pace(None, Some(rule)));
    sync(a, b);
    assert_eq!(a.room_settings().paces, b.room_settings().paces);
    let pace = a.room_settings().paces.remove(0);
    // One said nothing about the rule, and the other nothing about the phase.
    assert_eq!((pace.phase, pace.rule.testers), (WorkPhase::Test, 4));
}

/// In this state since `since`, by the clock of the tests.
fn one(number: u32, state: TaskState, since: u64, written: bool) -> Task {
    let mut task = item(number, state, "Sam");
    task.info.worker = Some(format!("a{number}@desk").parse().unwrap());
    task.info.reviewer = Some(format!("r{number}@desk").parse().unwrap());
    task.info.since = since;
    task.info.place.time.written = written.then_some(since);
    task
}

fn shown(phase: WorkPhase, since: u64) -> ProjectPace {
    ProjectPace {
        project: "SHOP".into(),
        phase,
        since,
        ..ProjectPace::default()
    }
}

#[test]
fn reviews_come_first_and_then_whoever_waits_longest() {
    use TaskState::{InWork, Review};
    let mut stuck = one(4, Review, 1, false);
    stuck.info.marks.push(Mark::AgentAway);
    let tasks = [
        one(1, InWork, 30, true),
        one(2, InWork, 20, true),
        one(3, Review, 90, false),
        stuck,
    ];
    let pace = pace_now(shown(WorkPhase::Test, 5), &tasks);
    let turns: Vec<_> = pace.turns.iter().map(ToString::to_string).collect();
    assert_eq!(turns, ["r3@desk", "a2@desk"]);
    assert_eq!(pace.written, ["SHOP-2", "SHOP-1"]);
}

#[test]
fn the_phase_changes_by_itself_only_when_all_is_written_or_all_is_tested() {
    use TaskState::{Done, InWork, Review, ToDo};
    use WorkPhase::{Test, Write};
    let mut waits = one(9, InWork, 50, false);
    waits.info.marks.push(Mark::AsksYou);
    for (phase, since, tasks, expected) in [
        (Write, 0, vec![], None),
        (Write, 0, vec![one(1, InWork, 50, false)], None),
        (Write, 0, vec![one(1, InWork, 50, true)], Some(Test)),
        (
            Write,
            0,
            vec![one(1, InWork, 50, true), one(2, InWork, 50, false)],
            None,
        ),
        // Whoever waits for the Human holds nobody back.
        (
            Write,
            0,
            vec![one(1, InWork, 50, true), waits.clone()],
            Some(Test),
        ),
        // The Human said "Write" after that, so it stays.
        (Write, 60, vec![one(1, InWork, 50, true)], None),
        (Test, 60, vec![one(1, InWork, 50, true)], None),
        (Test, 60, vec![one(1, Review, 50, false)], None),
        (
            Test,
            60,
            vec![one(1, Done, 50, false), one(2, ToDo, 50, false)],
            Some(Write),
        ),
        (Test, 60, vec![waits], Some(Write)),
    ] {
        let mut pace = pace_now(shown(phase, since), &tasks);
        assert_eq!(
            next_phase(&pace, &tasks),
            expected,
            "{phase:?} {since} {tasks:?}"
        );
        pace.rule.auto = false;
        assert_eq!(next_phase(&pace, &tasks), None);
        (pace.rule.auto, pace.rule.on) = (true, false);
        assert_eq!(next_phase(&pace, &tasks), None);
    }
}

#[test]
fn a_check_is_kept_with_its_commit_and_nothing_else_counts_as_one() {
    let (mut a, mut b) = shop();
    let (a, b) = (&mut a.engine, &mut b.engine);
    let task = begun(a, b);
    for (command, commit) in [
        ("test", "main"),
        ("test", ""),
        ("", COMMIT),
        ("test\nrm", COMMIT),
    ] {
        let wrong = refused(b, by("two"), ran(&task, command, commit));
        assert!(
            matches!(wrong, Refused::TaskForm(_)),
            "{command:?} {commit:?}"
        );
    }
    for number in 0..12 {
        act(b, by("two"), ran(&task, &format!("test {number}"), COMMIT));
    }
    sync(a, b);
    let checks = of(a, &task).info.place.time.checks;
    assert_eq!(checks.len(), murmur_proto::MAX_CHECK_RUNS);
    assert_eq!(checks.last().unwrap().command, "test 11");
    assert_eq!(checks[0].by, "two@beta".parse().ok());
    // It changes nothing else about the task.
    assert_eq!(of(a, &task).info.state, TaskState::InWork);
}

#[test]
fn all_time_of_a_task_is_counted_once() {
    let (mut a, mut b) = shop();
    let (a, b) = (&mut a.engine, &mut b.engine);
    change(a, level(Level::of(Preset::Light)));
    sync(a, b);
    let mut at = 1_000;
    let mut later = |hours: u64| {
        at += hours * HOUR;
        at
    };
    let new = a.act(by("one"), new("Customers can pay"), None, false, later(0));
    let task = TaskId::New(new.unwrap());
    let give = give(&task, agent(2, "two"));
    a.act(by("one"), give, None, false, later(1)).unwrap();
    sync(a, b);
    let begin = TaskAct::Begin { task: task.clone() };
    b.act_alone(by("two"), begin, vec![], later(2)).unwrap();
    b.act(by("two"), written(&task), None, false, later(3))
        .unwrap();
    b.act(by("two"), finish(&task), None, false, later(4))
        .unwrap();
    sync(a, b);
    let accept = TaskAct::Accept { task: task.clone() };
    a.act(Author::Human, accept, None, false, later(5)).unwrap();
    let time = of(a, &task).info.place.time;
    let hours = SpentOn::ALL.map(|on| time.spent.on(on) / HOUR);
    // The Human finished it, so the last part waited for them.
    assert_eq!(hours, [3, 3, 4, 0, 5], "{time:?}");
    assert_eq!(time.now, None);
    let last = of(a, &task).steps.pop().unwrap();
    assert_eq!(last.part, TaskPart::Human);
}
