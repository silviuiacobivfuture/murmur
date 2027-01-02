#![allow(clippy::unwrap_used)]

use murmur_proto::{PlaneId, ProjectInfo, RoomSettings, Work, WorkPhase, WorkRole};

use super::*;

const HOUR: u64 = 3_600_000;
const NOW: u64 = 1_000 * HOUR;

fn me() -> Address {
    "api@desk".parse().unwrap()
}

fn status() -> Status {
    let mut task = TaskInfo {
        key: "SHOP-1".into(),
        title: "Cards".into(),
        project: "SHOP".into(),
        state: TaskState::InWork,
        marks: Vec::new(),
        worker: Some(me()),
        reviewer: None,
        since: NOW - 2 * HOUR,
        sent: true,
        seen: String::new(),
        place: Default::default(),
    };
    task.place.time.now = Some((SpentOn::Work, NOW - 2 * HOUR));
    Status {
        tasks: vec![task],
        settings: RoomSettings {
            tasks: true,
            agents: vec![Work {
                agent: me(),
                roles: vec![WorkRole::Worker],
                project: Some("SHOP".into()),
                counts: false,
            }],
            projects: vec![ProjectInfo {
                missing: Vec::new(),
                off: Vec::new(),
                program: None,
                level: murmur_proto::Level::default(),
                id: PlaneId("p1".into()),
                key: "SHOP".into(),
                name: "Shop".into(),
                review: None,
                open: 1,
            }],
            paces: vec![ProjectPace {
                project: "SHOP".into(),
                ..ProjectPace::default()
            }],
            ..RoomSettings::default()
        },
        ..Status::default()
    }
}

#[test]
fn an_agent_sees_the_time_and_how_late_its_task_is() {
    let mut status = status();
    let time = &mut status.tasks[0].place.time;
    (time.expect, time.due) = (Some(HOUR), Some(NOW + HOUR));
    let said = of_turn(&status, &me(), NOW);
    for part in [
        "It is 1970-02-11",
        "SHOP-1, in work for 2 h, 1 h expected, LONGER THAN EXPECTED",
        "in 1 h, NEARLY LATE",
        "last news 2 h ago, which is old",
    ] {
        assert!(said.contains(part), "{part} in {said}");
    }
    status.tasks[0].place.time.due = Some(NOW - HOUR);
    assert!(of_turn(&status, &me(), NOW).contains("LATE since 1 h"));
    // Without a task of its own, an agent reads nothing more than before.
    assert_eq!(of_turn(&status, &"web@desk".parse().unwrap(), NOW), "");
}

/// Else an agent would be told on each turn that something changed.
#[test]
fn what_is_compared_has_no_clock_in_it() {
    let mut status = status();
    status.tasks[0].place.time.due = Some(NOW);
    assert_eq!(of_task(&status.tasks[0], None), ", due 1970-02-11");
    let before = part(&status, &me()).unwrap();
    status.settings.paces[0].written = vec!["SHOP-9".into()];
    status.settings.paces[0].writing = vec![me()];
    status.settings.paces[0].since = 9;
    assert_eq!(part(&status, &me()).unwrap(), before);
}

#[test]
fn each_agent_reads_whether_it_may_test_now() {
    let mut status = status();
    let may = |status: &Status| part(status, &me()).unwrap();
    assert!(may(&status).contains("You may run tests in SHOP now"));
    assert!(may(&status).contains("50 percent of the processor"));
    let writing = ["a@desk", "b@desk", "c@desk"].map(|agent| agent.parse().unwrap());
    status.settings.paces[0].writing = writing.to_vec();
    assert!(may(&status).contains("Run no tests, builds or servers in SHOP now"));
    status.settings.paces[0].phase = WorkPhase::Test;
    assert!(may(&status).contains("others test first"));
    status.settings.paces[0].turns = vec![me()];
    assert!(may(&status).contains("your turn to test"));
    assert!(may(&status).contains("25 percent"));
    status.settings.paces[0].rule.on = false;
    assert_eq!(part(&status, &me()), None);
}
