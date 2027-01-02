//! When agents write and test, and the time of tasks, for the tests of both screens.

use murmur_proto::{
    CheckRun, FlowTime, PaceSet, Paces, ProjectPace, Reply, Spent, SpentOn, Status, TaskState,
    TaskTime,
};

const HOUR: u64 = 60 * 60_000;

/// The first task in work is written, and its check passed on a commit.
pub fn of_shop(status: &mut Status) {
    let mut tasks = status.tasks.iter_mut();
    let found = tasks.find(|one| one.project == "SHOP" && one.state == TaskState::InWork);
    let mut pace = ProjectPace {
        project: "SHOP".into(),
        ..ProjectPace::default()
    };
    if let Some(task) = found {
        let since = task.since;
        task.place.time = TaskTime {
            due: Some(since + 400 * 24 * HOUR),
            expect: Some(2 * HOUR),
            written: Some(since),
            commit: Some("3ddfed41".into()),
            spent: Spent {
                waiting: HOUR,
                work: HOUR,
                ..Spent::default()
            },
            now: Some((SpentOn::Test, since)),
            checks: vec![CheckRun {
                command: "scripts/check.sh".into(),
                commit: "3ddfed41".into(),
                passed: true,
                at: since,
                by: task.worker.clone(),
                seen: true,
            }],
            ..TaskTime::default()
        };
        pace.written.push(task.key.clone());
    }
    status.settings.paces = vec![pace];
}

pub fn time() -> Option<FlowTime> {
    let spent = Spent {
        waiting: 2 * HOUR,
        work: 9 * HOUR,
        test: HOUR,
        review: 3 * HOUR,
        you: 5 * HOUR,
    };
    FlowTime::of([spent].into_iter())
}

pub fn set(status: &mut Status, key: Option<&String>, set: Option<PaceSet>) -> Reply {
    let paces = &mut status.settings.paces;
    let found = paces.iter_mut().find(|one| Some(&one.project) == key);
    if let (Some(pace), Some(set)) = (found, set) {
        pace.rule = set.on(pace.rule);
        pace.phase = set.phase.unwrap_or(pace.phase);
    }
    Reply::Paces(Paces {
        projects: paces.clone(),
        load: Some(420),
    })
}
