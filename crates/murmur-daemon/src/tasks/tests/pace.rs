//! Agents write, and then test what is written, with the real daemon on two machines.

use murmur_client::seen::{Tool, mark};
use murmur_proto::{MayTest, PaceSet, ProjectPace, WorkPhase};

use super::{flow::code, proof::uses, *};

const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";

fn ask(set: Option<PaceSet>) -> Request {
    Request::Task(TaskAsk::Pace {
        project: Some("shop".into()),
        set,
    })
}

fn phase(phase: WorkPhase) -> PaceSet {
    PaceSet {
        phase: Some(phase),
        ..PaceSet::default()
    }
}

async fn pace(machine: &Machine, set: Option<PaceSet>) -> ProjectPace {
    match machine.ask(ask(set)).await.unwrap() {
        Reply::Paces(mut paces) => paces.projects.remove(0),
        other => panic!("{other:?}"),
    }
}

async fn until(machine: &Machine, phase: WorkPhase) {
    let is_it = |status: &Status| {
        let pace = status.settings.pace_of("SHOP");
        pace.is_some_and(|pace| pace.phase == phase)
    };
    machine.until("the phase", is_it).await;
}

fn written(key: &str) -> NamedAct {
    TaskAct::Written {
        task: key.into(),
        what: "All of it is there. Test the sum.".into(),
        commit: Some(COMMIT.into()),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn all_is_written_then_tested_and_then_agents_write_again() {
    let (a, b, _plane) = shop(timing()).await;
    let key = begun(&a, &b).await;
    b.act(agent("api"), written(&key)).await.unwrap();
    until(&a, WorkPhase::Test).await;
    until(&b, WorkPhase::Test).await;
    let now = pace(&b, None).await;
    assert!(now.by_murmur && now.written == [key.as_str()], "{now:?}");
    let api = "api@beta".parse().unwrap();
    assert_eq!(now.may_test(&api), MayTest::Turn);
    b.works("s-api", false).await;
    let told = b.woken("s-api").await;
    assert!(
        told.contains("your turn to test") && told.contains(&key),
        "{told}"
    );
    b.act(agent("api"), finish(&key)).await.unwrap();
    b.until("the reviewer", |status| {
        status.tasks.iter().any(|task| task.reviewer.is_some())
    })
    .await;
    b.act(agent("eye"), proof(&key)).await.unwrap();
    until(&a, WorkPhase::Write).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn there_is_no_test_phase_without_something_to_test() {
    let (a, b, _plane) = shop(timing()).await;
    assert_eq!(
        code(a.ask(ask(Some(phase(WorkPhase::Test)))).await),
        "task.pace_rule"
    );
    begun(&a, &b).await;
    let now = pace(&a, Some(phase(WorkPhase::Test))).await;
    assert!(now.phase == WorkPhase::Test && !now.by_murmur);
    until(&b, WorkPhase::Test).await;
}

/// An agent changes neither the phase nor the rule, by no way.
#[tokio::test(flavor = "multi_thread")]
async fn only_the_human_changes_the_phase_and_the_rule() {
    let (a, b, _plane) = shop(timing()).await;
    begun(&a, &b).await;
    let before = pace(&a, None).await;
    let elsewhere = Place::Terminal("another".into());
    for place in [Place::Agent, elsewhere, Place::Nowhere] {
        *a.place.lock().unwrap() = place.clone();
        for set in [
            phase(WorkPhase::Test),
            PaceSet {
                on: Some(false),
                ..PaceSet::default()
            },
            PaceSet {
                testers: Some(50),
                ..PaceSet::default()
            },
        ] {
            let refused = code(a.ask(ask(Some(set))).await);
            assert!(refused.starts_with("login."), "{place:?}: {refused}");
        }
        // Everybody can look.
        assert_eq!(pace(&a, None).await, before);
    }
}

/// Whoever says it is no proof. What the hook saw is, for this commit.
#[tokio::test(flavor = "multi_thread")]
async fn a_check_that_murmur_saw_on_this_commit_is_not_run_again() {
    const CHECK: &str = "scripts/check.sh";
    let (a, b, _plane) = shop(timing()).await;
    let set = TaskAsk::Levels {
        project: Some("SHOP".into()),
        set: None,
        program: Some(CHECK.into()),
    };
    a.ask(Request::Task(set)).await.unwrap();
    b.until("the command", |status| {
        status.settings.projects[0].program.is_some()
    })
    .await;
    let key = begun(&a, &b).await;
    let ran = |seen| TaskAct::Ran {
        task: key.clone(),
        command: CHECK.into(),
        commit: COMMIT.into(),
        passed: true,
        seen,
    };
    uses(&b, "s-api", Tool::Edit);
    // It claims that murmur saw it.
    let Reply::Task(task) = b.act(agent("api"), ran(true)).await.unwrap() else {
        panic!()
    };
    assert!(!task.info.place.time.checks[0].seen);
    let refused = b.act(agent("api"), finish(&key)).await;
    assert_eq!(code(refused), "task.no_check");
    uses(&b, "s-api", Tool::Ran(mark(CHECK)));
    let Reply::Task(task) = b.act(agent("api"), ran(false)).await.unwrap() else {
        panic!()
    };
    assert!(task.info.place.time.checks[1].seen);
    b.act(agent("api"), finish(&key)).await.unwrap();
}
