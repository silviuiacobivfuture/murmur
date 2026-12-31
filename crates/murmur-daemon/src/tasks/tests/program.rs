//! The command that has to end well before a task is finished, and what the next worker
//! hears of the one before.

use murmur_client::seen::{Tool, mark};
use murmur_proto::{AgentRoles, RoomPatch, WorkRole};

use super::{flow::code, proof::uses, *};
use crate::tasks::agent_ref;

const CHECK: &str = "scripts/check.sh";

async fn sets(machine: &Machine, program: &str) {
    let ask = Request::Task(TaskAsk::Levels {
        project: Some("SHOP".into()),
        set: None,
        program: Some(program.into()),
    });
    assert_eq!(code(machine.ask(ask).await), "change.needs_pin");
    let change = Change::Program {
        project: project(),
        key: "SHOP".into(),
        command: Some(program.into()),
    };
    super::change(machine, change);
}

async fn task(machine: &Machine, key: &str) -> murmur_proto::Task {
    let ask = Request::Task(TaskAsk::Show { task: key.into() });
    match machine.ask(ask).await.unwrap() {
        Reply::Task(task) => task,
        other => panic!("{other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn work_is_finished_only_after_the_command_ended_well() {
    let (a, b, _plane) = shop(timing()).await;
    sets(&a, CHECK).await;
    let has_it = |status: &Status| status.settings.projects[0].program.is_some();
    b.until("the command", has_it).await;
    let key = begun(&a, &b).await;
    // It ran in the background, with something added, or before the last change.
    for tools in [
        &[Tool::Other][..],
        &[Tool::Ran(mark("scripts/check.sh | tail"))],
        &[Tool::Ran(mark(CHECK)), Tool::Edit],
        &[Tool::Ran(mark(CHECK)), Tool::Failed(mark(CHECK))],
    ] {
        for tool in tools {
            uses(&b, "s-api", tool.clone());
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
        let refused = b.act(agent("api"), finish(&key)).await;
        assert_eq!(code(refused), "task.no_check", "{tools:?}");
    }
    assert_eq!(task(&b, &key).await.program, None);
    uses(&b, "s-api", Tool::Ran(mark(CHECK)));
    b.act(agent("api"), finish(&key)).await.unwrap();
    let told = b.woken("s-eye").await;
    let seen = "murmur saw `scripts/check.sh` pass less than a minute before it was finished";
    assert!(told.contains(seen), "{told}");
    a.until_task(TaskState::Review).await;
    let program = task(&a, &key).await.program.unwrap();
    assert_eq!(program.command, CHECK);
    assert!(program.passed.is_some());
}

#[tokio::test(flavor = "multi_thread")]
async fn where_no_hook_says_anything_the_reviewer_hears_that() {
    let (a, b, _plane) = shop(timing()).await;
    sets(&a, CHECK).await;
    let key = begun(&a, &b).await;
    b.act(agent("api"), finish(&key)).await.unwrap();
    let told = b.woken("s-eye").await;
    assert!(
        told.contains("murmur could not see whether `scripts/check.sh` passed"),
        "{told}"
    );
    assert_eq!(task(&b, &key).await.program.unwrap().passed, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_next_worker_hears_what_the_one_before_left() {
    let (a, b, _plane) = shop(timing()).await;
    sets(&a, CHECK).await;
    let eye = |engine: &mut Engine| agent_ref(engine, &"eye@beta".parse().unwrap());
    let eye = a.hub.update(eye).unwrap();
    let patch = RoomPatch {
        roles: vec![AgentRoles {
            agent: eye,
            roles: vec![WorkRole::Worker],
        }],
        ..RoomPatch::default()
    };
    a.hub
        .update(|engine| engine.set_room(Author::Human, patch, now()))
        .unwrap();
    let key = begun(&a, &b).await;
    let stop = TaskAct::Stop {
        task: key.clone(),
        why: "The bank wants a new key.".into(),
    };
    b.act(agent("api"), stop).await.unwrap();
    let is_free = |status: &Status| status.tasks.iter().any(|task| task.worker.is_none());
    a.until("it is free", is_free).await;
    let give = TaskAct::Give {
        task: key.clone(),
        to: "eye@beta".parse().unwrap(),
        note: String::new(),
    };
    a.act(agent("one"), give).await.unwrap();
    let told = b.woken("s-eye").await;
    for part in [
        "api@beta worked on it before you.",
        "Its files are on this machine, in `/work`",
        "run exactly this command, with nothing added and not in the background",
        "| Why it stopped: The bank wants a new key.",
    ] {
        assert!(told.contains(part), "{part} in {told}");
    }
}
