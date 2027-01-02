//! `murmur room pace`, and the time of tasks.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use murmur_proto::{
    CheckRun, FlowTime, PaceSet, Paces, ProjectPace, Reply, Request, Spent, TaskAsk, WorkPhase,
    day_end,
};

const HOUR: u64 = 3_600_000;

fn answers(request: &Request) -> Option<Reply> {
    let Request::Task(TaskAsk::Pace { set, .. }) = request else {
        return None;
    };
    let set = set.unwrap_or_default();
    Some(Reply::Paces(Paces {
        projects: vec![ProjectPace {
            project: "SHOP".into(),
            phase: set.phase.unwrap_or_default(),
            rule: set.on(Default::default()),
            written: vec!["SHOP-3".into()],
            ..ProjectPace::default()
        }],
        load: Some(425),
    }))
}

fn daemon() -> impl FnMut(&Request) -> Reply + Send {
    let mut others = careful(with_tasks());
    move |request| answers(request).unwrap_or_else(|| others(request))
}

fn sets(world: &World) -> Vec<Option<PaceSet>> {
    let asks = world.changes().into_iter();
    let asks = asks.filter_map(|request| match request {
        Request::Task(TaskAsk::Pace { set, .. }) => Some(set),
        _ => None,
    });
    asks.collect()
}

#[tokio::test]
async fn it_shows_the_phase_the_rule_and_the_load() {
    let mut world = World::new();
    let code = world.run(&["room", "pace"], daemon()).await;
    assert_eq!(code, 0, "{}", world.err.text());
    let text = world.out.text();
    for part in [
        "SHOP  Write",
        "Written, not tested: SHOP-3",
        "Up to 5 agents write at once.",
        "42 percent busy",
    ] {
        assert!(text.contains(part), "{part} in {text}");
    }
    assert_eq!(sets(&world), [None]);
}

#[tokio::test]
async fn the_human_changes_the_phase_and_the_rule() {
    let test = PaceSet {
        phase: Some(WorkPhase::Test),
        ..PaceSet::default()
    };
    let rule = PaceSet {
        writers: Some(3),
        quiet_above: Some(1),
        testers: Some(1),
        processor: Some(30),
        auto: Some(false),
        ..PaceSet::default()
    };
    let off = PaceSet {
        on: Some(false),
        ..PaceSet::default()
    };
    for (line, expected) in [
        ("room pace shop test", test),
        (
            "room pace SHOP --writers 3 --quiet-above 1 --testers 1 --processor 30 --auto off",
            rule,
        ),
        ("room pace SHOP --rule off", off),
    ] {
        let mut world = World::new();
        world.person(&[]);
        let line: Vec<_> = line.split(' ').collect();
        let code = world.run(&line, daemon()).await;
        assert_eq!(code, 0, "{}", world.err.text());
        assert_eq!(sets(&world), [Some(expected)]);
    }
}

#[tokio::test]
async fn a_task_gets_a_day_and_a_time() {
    let mut world = World::new();
    world.person(&[]);
    let line = "tasks plan SHOP-3 --due 2027-01-05 --expect 90m";
    let line: Vec<_> = line.split(' ').collect();
    let code = world.run(&line, careful(with_tasks())).await;
    assert_eq!(code, 0, "{}", world.err.text());
    let asks = world.changes().into_iter();
    let mut plans = asks.filter_map(|request| match request {
        Request::Task(TaskAsk::Plan { plan, .. }) => Some(plan),
        _ => None,
    });
    let plan = plans.next().unwrap();
    assert_eq!(
        (plan.due, plan.expect),
        (day_end("2027-01-05"), Some(5_400_000))
    );
    for wrong in [["--due", "soon"], ["--expect", "2"], ["--expect", "0h"]] {
        let mut world = World::new();
        let line = ["tasks", "plan", "SHOP-3", wrong[0], wrong[1]];
        assert_ne!(
            world.run(&line, careful(with_tasks())).await,
            0,
            "{wrong:?}"
        );
    }
}

#[tokio::test]
async fn show_says_how_late_it_is_what_is_written_and_which_checks_passed() {
    let mut others = careful(with_tasks());
    let daemon = move |request: &Request| {
        let mut reply = others(request);
        if let Reply::Task(task) = &mut reply {
            let time = &mut task.info.place.time;
            time.written = Some(NOW - HOUR);
            time.commit = Some("0123456789".into());
            time.due = Some(NOW - 2 * HOUR);
            time.spent = Spent {
                work: 3 * HOUR,
                ..Spent::default()
            };
            time.checks = vec![CheckRun {
                command: "scripts/\x1b[31mcheck.sh".into(),
                commit: "0123456789".into(),
                passed: true,
                at: NOW,
                by: None,
                seen: true,
            }];
        }
        reply
    };
    let mut world = World::new();
    assert_eq!(world.run(&["tasks", "show", "SHOP-3"], daemon).await, 0);
    let text = world.out.text();
    for part in [
        "Written, not tested, for 1h, commit 0123456789",
        "late for 2 h",
        "Work 3 h",
        "passed on 0123456789, murmur saw it",
    ] {
        assert!(text.contains(part), "{part} in {text}");
    }
    assert!(!text.contains('\x1b'), "{text}");
}

#[tokio::test]
async fn the_flow_says_where_the_time_went() {
    let spent = Spent {
        waiting: 6 * HOUR,
        work: 2 * HOUR,
        ..Spent::default()
    };
    let mut found = flows(&with_tasks().tasks);
    found.projects[0].time = FlowTime::of([spent].into_iter());
    let mut others = careful(with_tasks());
    let daemon = move |request: &Request| match request {
        Request::Task(TaskAsk::Flow { .. }) => Reply::Flows(found.clone()),
        other => others(other),
    };
    let mut world = World::new();
    assert_eq!(world.run(&["tasks", "flow"], daemon).await, 0);
    let text = world.out.text();
    for part in [
        "Where the time went (1 task",
        "Waiting: 6 h",
        "Largest loss:",
        "75 percent",
    ] {
        assert!(text.contains(part), "{part} in {text}");
    }
}
