//! A reviewer that says it tried something, and what its own machine saw of it.

use murmur_client::{
    instances::{Note, folder},
    seen::{Tool, Used, note},
};
use murmur_proto::{Check, Level, Mark, Preset};

use super::{flow::code, *};

/// What a hook of this Claude writes down after a tool.
pub(super) fn uses(machine: &Machine, session: &str, what: Tool) {
    let socket = socket(&machine.folder);
    let folder = folder(&socket).unwrap();
    std::fs::create_dir_all(&folder).unwrap();
    let its = Note {
        claude_session: session.into(),
        ..Note::default()
    };
    let json = serde_json::to_vec(&its).unwrap();
    std::fs::write(folder.join("77.json"), json).unwrap();
    let used = Used {
        at: now(),
        claude_session: session.into(),
        what,
    };
    note(&socket, 77, &used);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_reviewer_that_did_nothing_is_refused_and_the_human_finishes_after_it() {
    let (a, b, plane) = shop(timing()).await;
    let level = Level::of(Preset::Normal).with(Check::YouFinish, true);
    let project = Some("SHOP".into());
    let set = Some(level);
    let ask = Request::Task(TaskAsk::Levels {
        project,
        set,
        program: None,
    });
    a.ask(ask).await.unwrap();
    let key = begun(&a, &b).await;
    uses(&b, "s-eye", Tool::Other);
    tokio::time::sleep(Duration::from_millis(5)).await;
    b.act(agent("api"), finish(&key)).await.unwrap();
    let told = b.woken("s-eye").await;
    assert!(told.contains("accept it with `tried`"), "{told}");
    // Before the review it used a tool, and since then only those of murmur.
    uses(&b, "s-eye", Tool::None);
    let refused = b.act(agent("eye"), proof(&key)).await;
    assert_eq!(code(refused), "task.nothing_tried");
    uses(&b, "s-eye", Tool::Other);
    let waiting = |status: &Status| {
        let mut tasks = status.tasks.iter();
        tasks.any(|task| task.marks.contains(&Mark::NeedsFinish))
    };
    assert!(!waiting(&a.status().await));
    b.act(agent("eye"), proof(&key)).await.unwrap();
    a.until("it waits for the Human", waiting).await;
    a.act(Sender::User, TaskAct::Accept { task: key.clone() })
        .await
        .unwrap();
    b.until("no open task", |status| status.tasks.is_empty())
        .await;
    drop(plane);
}
