#![allow(clippy::unwrap_used)]

use murmur_proto::{SpentOn, TaskInfo, TaskPlace, TaskTime};

use super::*;

const HOUR: u64 = 3_600_000;
const NOW: u64 = 1_000 * HOUR;

fn me() -> Address {
    "api@desk".parse().unwrap()
}

fn task(number: u32, worker: &str, time: TaskTime) -> Task {
    Task {
        proof: Default::default(),
        answers: Vec::new(),
        program: None,
        id: Some(murmur_proto::TaskId::Plane {
            project: murmur_proto::PlaneId("p1".into()),
            item: murmur_proto::PlaneId(number.to_string()),
        }),
        info: TaskInfo {
            key: format!("SHOP-{number}"),
            title: String::new(),
            project: "SHOP".into(),
            state: TaskState::InWork,
            marks: Vec::new(),
            worker: worker.parse().ok(),
            reviewer: None,
            since: NOW,
            sent: true,
            seen: String::new(),
            place: TaskPlace {
                time,
                ..TaskPlace::default()
            },
        },
        text: String::new(),
        written_by: String::new(),
        module: None,
        url: None,
        result: String::new(),
        rounds: 0,
        steps: Vec::new(),
    }
}

fn hear(
    paces: &[ProjectPace],
    tasks: &[Task],
    known: &mut Vec<u64>,
    leads: bool,
    now: u64,
) -> Vec<String> {
    let (lines, all) = news(paces, tasks, known, (&me(), leads), now);
    *known = all;
    lines
}

#[test]
fn a_late_task_is_said_once_and_again_only_for_another_day() {
    let time = |due| TaskTime {
        due: Some(due),
        ..TaskTime::default()
    };
    let mut known = Vec::new();
    let mut tasks = vec![task(1, "api@desk", time(NOW + 10 * HOUR))];
    assert!(hear(&[], &tasks, &mut known, false, NOW).is_empty());
    let soon = hear(&[], &tasks, &mut known, false, NOW + 9 * HOUR);
    assert!(
        soon.len() == 1 && soon[0].contains("nearly late"),
        "{soon:?}"
    );
    assert!(hear(&[], &tasks, &mut known, false, NOW + 9 * HOUR + 1).is_empty());
    let late = hear(&[], &tasks, &mut known, false, NOW + 11 * HOUR);
    assert!(late.len() == 1 && late[0].contains("is late"), "{late:?}");
    assert!(hear(&[], &tasks, &mut known, false, NOW + 500 * HOUR).is_empty());
    tasks[0].info.place.time.due = Some(NOW + 600 * HOUR);
    assert!(hear(&[], &tasks, &mut known, false, NOW + 500 * HOUR).is_empty());
    assert_eq!(
        hear(&[], &tasks, &mut known, false, NOW + 601 * HOUR).len(),
        1
    );
}

#[test]
fn only_whoever_has_it_and_the_lead_hear_that_a_task_is_late() {
    let time = TaskTime {
        due: Some(NOW - 1),
        ..TaskTime::default()
    };
    let tasks = [task(1, "web@desk", time)];
    assert!(hear(&[], &tasks, &mut Vec::new(), false, NOW).is_empty());
    let lead = hear(&[], &tasks, &mut Vec::new(), true, NOW);
    assert!(lead[0].contains("web@desk has it"), "{lead:?}");
}

#[test]
fn work_that_takes_longer_than_expected_is_said() {
    let time = TaskTime {
        expect: Some(HOUR),
        now: Some((SpentOn::Work, NOW)),
        ..TaskTime::default()
    };
    let tasks = [task(1, "api@desk", time)];
    let mut known = Vec::new();
    assert!(hear(&[], &tasks, &mut known, false, NOW + HOUR).is_empty());
    let over = hear(&[], &tasks, &mut known, false, NOW + 2 * HOUR);
    assert!(over[0].contains("2 h, and 1 h was expected"), "{over:?}");
    assert!(hear(&[], &tasks, &mut known, false, NOW + 9 * HOUR).is_empty());
}

#[test]
fn each_agent_hears_once_when_it_is_its_turn_to_test() {
    let time = TaskTime {
        written: Some(NOW),
        ..TaskTime::default()
    };
    let tasks = [task(1, "api@desk", time)];
    let mut pace = ProjectPace {
        project: "SHOP".into(),
        phase: WorkPhase::Test,
        since: 5,
        ..ProjectPace::default()
    };
    let mut known = Vec::new();
    let waits = hear(&[pace.clone()], &tasks, &mut known, false, NOW);
    assert!(waits[0].contains("others test first"), "{waits:?}");
    assert!(hear(&[pace.clone()], &tasks, &mut known, false, NOW).is_empty());
    pace.turns = vec![me()];
    let turn = hear(&[pace.clone()], &tasks, &mut known, false, NOW);
    assert!(turn[0].contains("your turn to test: SHOP-1"), "{turn:?}");
    assert!(hear(&[pace.clone()], &tasks, &mut known, false, NOW).is_empty());
    // Another test phase is something new.
    pace.since = 6;
    assert_eq!(
        hear(&[pace.clone()], &tasks, &mut known, false, NOW).len(),
        1
    );
    // Whoever has nothing to do there hears nothing.
    let other = [task(2, "web@desk", TaskTime::default())];
    assert!(hear(&[pace], &other, &mut Vec::new(), false, NOW).is_empty());
}
