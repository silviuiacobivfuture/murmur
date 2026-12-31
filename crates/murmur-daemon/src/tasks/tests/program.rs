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
    // Without a PIN, the login shows the Human. See `levels_login` for who has none.
    machine.ask(ask).await.unwrap();
}

fn makes_eye_a_worker(a: &Machine) {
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
    makes_eye_a_worker(&a);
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

/// Both can begin in the same moment, so both hear it before one of them has begun.
#[tokio::test(flavor = "multi_thread")]
async fn whoever_could_not_begin_in_the_same_folder_hears_when_it_can() {
    let (a, b, _plane) = shop(timing()).await;
    makes_eye_a_worker(&a);
    let mut keys = Vec::new();
    for (title, to) in [
        ("Customers can pay by card", "api@beta"),
        ("A receipt arrives by letter", "eye@beta"),
    ] {
        let key = made(&a, title).await;
        let give = TaskAct::Give {
            task: key.clone(),
            to: to.parse().unwrap(),
            note: String::new(),
        };
        a.act(agent("one"), give).await.unwrap();
        keys.push(key);
    }
    let both = async {
        loop {
            let begin = |engine: &mut Engine| {
                let sessions = ["s-api", "s-eye"];
                let mut read = Vec::new();
                for session in sessions {
                    let items = engine.ready(session, false)?;
                    read.push(items.iter().map(|item| item.id).collect::<Vec<_>>());
                }
                let is_there = read.iter().all(|ids| !ids.is_empty());
                for (session, ids) in sessions.iter().zip(&read).filter(|_| is_there) {
                    engine.delivered(session, ids, now())?;
                }
                Ok::<_, murmur_engine::EngineError>(is_there)
            };
            if b.hub.update(begin).unwrap() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    timeout(PATIENCE, both).await.unwrap();
    let state = |key: &str| {
        let key = key.to_owned();
        let b = &b;
        async move { task(b, &key).await.info.state }
    };
    assert_eq!(state(&keys[0]).await, TaskState::InWork);
    assert_eq!(state(&keys[1]).await, TaskState::ToDo);
    // It sees that it has to wait, and ends its turn.
    b.works("s-eye", true).await;
    b.reports("s-eye", false, Some(TurnEnd::Silent)).await;
    b.act(agent("api"), finish(&keys[0])).await.unwrap();
    let told = b.woken("s-eye").await;
    assert!(
        told.contains("You can begin now") && told.contains(&keys[1]),
        "{told}"
    );
    // The daemon notes it when the agent has read the message, a moment later.
    let begins = async {
        while state(&keys[1]).await != TaskState::InWork {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    timeout(PATIENCE, begins).await.unwrap();
}
