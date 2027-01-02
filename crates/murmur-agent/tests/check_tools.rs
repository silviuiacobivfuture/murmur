//! An agent asks whether a check has to run, and says what came out of it.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::work::{shopping, work};
use murmur_proto::{CheckRun, ProjectPace, Request, TaskAct, TaskAsk};
use serde_json::json;

const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";

fn run(commit: &str) -> CheckRun {
    CheckRun {
        command: "scripts/check.sh".into(),
        commit: commit.into(),
        passed: true,
        at: 5,
        by: "web@desk".parse().ok(),
        seen: true,
    }
}

fn acts(requests: &[Request]) -> Vec<TaskAct<murmur_core::Address, String>> {
    let act = |request: &Request| match request {
        Request::Task(TaskAsk::Act { act, .. }) => Some(act.clone()),
        _ => None,
    };
    requests.iter().filter_map(act).collect()
}

fn ran(passed: bool) -> TaskAct<murmur_core::Address, String> {
    TaskAct::Ran {
        task: "SHOP-1".into(),
        command: "scripts/check.sh".into(),
        commit: COMMIT.into(),
        passed,
        seen: false,
    }
}

#[tokio::test]
async fn a_check_that_passed_on_this_commit_is_not_run_again() {
    let (fake, mut client) = shopping().await;
    fake.state().work.tasks[0].place.time.checks = vec![run(COMMIT)];
    let ask = json!({"task": "SHOP-1", "command": "scripts/check.sh", "commit": COMMIT});
    let (text, failed) = client.call("task_check", ask.clone()).await;
    assert!(!failed && text.contains("Still valid"), "{text}");
    assert!(text.contains("by web@desk (murmur saw it)"), "{text}");
    assert_eq!(acts(&work(&fake)), [ran(true)]);
    // Something changed since, so it has to run.
    fake.state().work.tasks[0].place.time.checks = vec![run("fedcba9876543210")];
    let (text, failed) = client.call("task_check", ask).await;
    assert!(!failed && text.contains("Run it, and then call"), "{text}");
    assert_eq!(acts(&work(&fake)).len(), 1);
}

#[tokio::test]
async fn while_many_write_it_says_not_to_run_it() {
    let (fake, mut client) = shopping().await;
    let writing = ["a@desk", "b@desk", "c@desk"].map(|agent| agent.parse().unwrap());
    fake.state().work.settings.paces = vec![ProjectPace {
        project: "SHOP".into(),
        writing: writing.to_vec(),
        ..ProjectPace::default()
    }];
    let ask = json!({"task": "SHOP-1", "command": "scripts/check.sh", "commit": COMMIT});
    let (text, failed) = client.call("task_check", ask).await;
    assert!(!failed && text.contains("Run no tests"), "{text}");
    assert!(!text.contains("Run it, and then"), "{text}");
}

#[tokio::test]
async fn what_came_out_is_noted_and_only_a_commit_is_one() {
    let (fake, mut client) = shopping().await;
    for passed in [true, false] {
        let said = json!({"task": "SHOP-1", "command": "scripts/check.sh", "commit": COMMIT,
            "passed": passed});
        let (text, failed) = client.call("task_check", said).await;
        assert!(!failed, "{text}");
    }
    assert_eq!(acts(&work(&fake)), [ran(true), ran(false)]);
    for commit in ["main", "", "HEAD"] {
        let ask = json!({"task": "SHOP-1", "command": "x", "commit": commit});
        assert!(client.call("task_check", ask).await.1, "{commit}");
    }
}

#[tokio::test]
async fn a_task_is_written_with_its_commit() {
    let (fake, mut client) = shopping().await;
    let text = "Plata cu cardul este gata. De testat suma.";
    let written = json!({"task": "SHOP-1", "to": "written", "text": text, "commit": COMMIT});
    let (said, failed) = client.call("task_move", written).await;
    assert!(
        !failed && said.contains("You can begin the next task"),
        "{said}"
    );
    let expected = TaskAct::Written {
        task: "SHOP-1".into(),
        what: text.into(),
        commit: Some(COMMIT.into()),
    };
    assert_eq!(acts(&work(&fake)), [expected]);
    let wrong = json!({"task": "SHOP-1", "to": "goes_on", "commit": COMMIT});
    assert!(client.call("task_move", wrong).await.1);
}

#[tokio::test]
async fn the_time_of_a_task_is_set_with_its_plan() {
    let (fake, mut client) = shopping().await;
    let plan =
        json!({"task": "SHOP-1", "due": "2027-01-05", "expected_minutes": 90, "priority": "high"});
    let (text, failed) = client.call("task_plan", plan).await;
    assert!(!failed, "{text}");
    let asked = work(&fake).pop().unwrap();
    let Request::Task(TaskAsk::Plan { plan, .. }) = asked else {
        panic!("{asked:?}");
    };
    assert_eq!(plan.due, Some(1_799_193_599_999));
    assert_eq!(plan.expect, Some(5_400_000));
    assert_eq!(plan.priority, Some(murmur_proto::Priority::High));
    let wrong = json!({"task": "SHOP-1", "due": "tomorrow"});
    let (text, failed) = client.call("task_plan", wrong).await;
    assert!(failed && text.contains("2027-01-05"), "{text}");
}
