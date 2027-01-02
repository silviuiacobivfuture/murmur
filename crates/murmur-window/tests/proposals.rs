//! What agents propose, above the list of tasks.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use murmur_proto::{Judged, NamedAct, Proposal, Request, TaskAct, TaskAsk};
use support::{
    State, board, data,
    look::{SIZE, choose, enabled, hides, shows},
    stage::Stage,
};

fn acts(stage: &Stage) -> Vec<NamedAct> {
    let act = |request| match request {
        Request::Task(TaskAsk::Act { act, .. }) => Some(act),
        _ => None,
    };
    stage.seen().into_iter().filter_map(act).collect()
}

fn proposing() -> State {
    let mut state = data::busy();
    state.status.approvals.clear();
    assert!(board::play("tasks", &mut state.status));
    state.status.proposals = vec![Proposal {
        key: "1a2b3c4d".into(),
        by: "reviewer@desk".parse().ok(),
        project: None,
        about: None,
        title: "Customers can pay by card".into(),
        text: "Why: many give up.".into(),
        at: 5,
        answer: None,
    }];
    state
}

#[test]
fn a_proposal_can_be_joined_with_a_task_that_is_there() {
    let state = proposing();
    let mut tasks = state.status.tasks.iter();
    let task = tasks.find(|task| task.state.is_open()).unwrap().clone();
    let mut stage = Stage::new(Some(state), SIZE);
    stage.view("Tasks");
    choose(&mut stage, "Join it with a task that is there", &task.title);
    let joined = TaskAct::Judge {
        proposal: "1a2b3c4d".into(),
        verdict: Judged::Joined,
        task: Some(task.key),
        note: String::new(),
    };
    assert_eq!(acts(&stage), [joined]);
}

#[test]
fn proposals_of_agents_are_above_the_tasks_and_can_be_answered() {
    let judge = |verdict, note: &str| TaskAct::Judge {
        proposal: "1a2b3c4d".into(),
        verdict,
        task: None,
        note: note.into(),
    };
    let mut stage = Stage::new(Some(proposing()), SIZE);
    stage.view("Tasks");
    shows(
        &stage,
        &[
            "Proposed by agents (1)",
            "Customers can pay by card",
            "waits for the lead",
        ],
    );
    stage.click("Add it as a task");
    assert_eq!(acts(&stage), [judge(Judged::Added, "")]);

    let mut stage = Stage::new(Some(proposing()), SIZE);
    stage.view("Tasks");
    stage.click("Refuse");
    assert!(!enabled(&stage, "Refuse it"), "a refusal needs a reason");
    stage.click("Not now");
    hides(&stage, &["Note for the agent"]);
    assert!(acts(&stage).is_empty());
}

#[test]
fn an_answer_can_have_a_note() {
    let mut stage = Stage::new(Some(proposing()), SIZE);
    stage.view("Tasks");
    stage.click("Add a note");
    stage.click("Note for the agent");
    stage.write("Good idea.");
    stage.click("Add it as a task");
    let added = TaskAct::Judge {
        proposal: "1a2b3c4d".into(),
        verdict: Judged::Added,
        task: None,
        note: "Good idea.".into(),
    };
    assert_eq!(acts(&stage), [added]);
    hides(&stage, &["Note for the agent"]);
}
