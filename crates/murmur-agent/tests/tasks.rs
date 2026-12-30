//! What an agent is told about its room and tasks, and what happens when it
//! ends a turn with a task open.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{
    Fake, from_agent,
    work::{shop, task, written},
};
use murmur_agent::{HookEvent, Output, handle_hook};
use murmur_proto::{
    AgentStatus, Author, Mark, Request, RoomSettings, TaskState, TurnEnd, WorkRole,
};
use serde_json::{Value, json};

const WORKER: &[WorkRole] = &[WorkRole::Worker];
const REVIEWER: &[WorkRole] = &[WorkRole::Reviewer];

async fn hook(event: HookEvent, fake: &Fake, mut input: Value) -> Output {
    input["session_id"] = "s1".into();
    handle_hook(event, input.to_string().as_bytes(), &fake.context).await
}

/// The end of a turn while nothing runs in the background.
fn ends() -> Value {
    json!({"background_tasks": [], "session_crons": [], "stop_hook_active": false,
        "last_assistant_message": "Here is what I did."})
}

fn said(output: &Output) -> String {
    if output.stdout.is_empty() {
        return String::new();
    }
    let json: Value = serde_json::from_str(&output.stdout).unwrap();
    let text = json["hookSpecificOutput"]["additionalContext"].as_str();
    text.unwrap().to_owned()
}

/// Whether each reported turn works, and how it ended.
fn turns(fake: &Fake) -> Vec<(bool, Option<TurnEnd>)> {
    let state = fake.state();
    let turns = state.requests.iter().filter_map(|request| match request {
        Request::Turn { working, end, .. } => Some((*working, end.clone())),
        _ => None,
    });
    turns.collect()
}

/// builder@desk is a worker in SHOP and has SHOP-1 in work.
async fn working() -> Fake {
    let fake = Fake::start().await;
    fake.enable("s1", "builder");
    let mut state = fake.state();
    state.work.settings = shop(&[("builder@desk", WORKER), ("reviewer@laptop", REVIEWER)]);
    state.work.tasks = vec![task("SHOP-1", TaskState::InWork, Some("builder@desk"))];
    state.work.lead = "reviewer@laptop".parse().ok();
    drop(state);
    fake
}

#[tokio::test]
async fn an_agent_that_stops_with_an_open_task_is_reminded_once() {
    let fake = working().await;
    let output = hook(HookEvent::Stop, &fake, ends()).await;
    assert_eq!((output.code, output.stderr.as_str()), (0, ""));
    let json: Value = serde_json::from_str(&output.stdout).unwrap();
    // Nothing else, or Claude Code would refuse the whole.
    assert_eq!(json.as_object().unwrap().len(), 2);
    assert_eq!(json["decision"], "block");
    let reason = json["reason"].as_str().unwrap();
    assert!(reason.starts_with("The task SHOP-1 is still"), "{reason}");
    assert!(!reason.contains("Title of"), "{reason}");
    // The Human gets the answer, and then sees that it goes on.
    assert_eq!(turns(&fake), [(false, None), (true, None)]);
    assert_eq!(fake.state().agents["s1"].status, AgentStatus::Working);

    let mut again = ends();
    again["stop_hook_active"] = true.into();
    let output = hook(HookEvent::Stop, &fake, again).await;
    assert_eq!(output, Output::default(), "reminded twice");
    assert_eq!(turns(&fake).pop(), Some((false, Some(TurnEnd::Silent))));
    assert_eq!(fake.state().agents["s1"].status, AgentStatus::Idle);

    // The daemon marks it then, and nobody is reminded in later turns.
    fake.state().work.tasks[0].marks = vec![Mark::Silent];
    let output = hook(HookEvent::Stop, &fake, ends()).await;
    assert_eq!(output, Output::default());
}

/// Claude Code says at the end of a turn that murmur began that a hook was active.
/// Most tasks arrive like that, so their workers would never be reminded.
#[tokio::test]
async fn an_agent_that_murmur_woke_is_reminded_once_too() {
    let fake = working().await;
    let mut active = ends();
    active["stop_hook_active"] = true.into();
    fake.arrive(from_agent(1, "Your next task"));
    let woken = hook(HookEvent::Wait, &fake, ends()).await;
    assert_eq!(woken.code, 2);
    let output = hook(HookEvent::Stop, &fake, active.clone()).await;
    assert!(output.stdout.contains("block"), "{output:?}");
    assert_eq!(turns(&fake).pop(), Some((true, None)));
    let output = hook(HookEvent::Stop, &fake, active).await;
    assert_eq!(output, Output::default(), "reminded twice");
    assert_eq!(turns(&fake).pop(), Some((false, Some(TurnEnd::Silent))));
}

#[tokio::test]
async fn nobody_is_held_back_without_a_reason() {
    let fake = working().await;
    let shell = json!({"id": "1", "type": "shell", "status": "running"});
    let cron = json!({"id": "1", "schedule": "0 9 * * 1-5"});
    for (field, value) in [
        ("background_tasks", json!([shell])),
        ("session_crons", json!([cron])),
    ] {
        for is_active in [false, true] {
            let mut input = ends();
            input[field] = value.clone();
            input["stop_hook_active"] = is_active.into();
            let output = hook(HookEvent::Stop, &fake, input).await;
            assert_eq!(output, Output::default(), "{field}");
            assert_eq!(turns(&fake).pop(), Some((false, Some(TurnEnd::Later))));
        }
    }
    // Older versions do not say whether something runs, nor may forms change.
    for tasks in [Value::Null, json!("none"), json!({"a": 1})] {
        let mut input = ends();
        input["background_tasks"] = tasks;
        let output = hook(HookEvent::Stop, &fake, input).await;
        assert_eq!(output, Output::default());
        assert_eq!(turns(&fake).pop(), Some((false, None)));
    }
    let own = Some("builder@desk");
    for (state, worker, mark) in [
        (TaskState::InWork, Some("reviewer@laptop"), None),
        (TaskState::InWork, None, None),
        (TaskState::ToDo, own, None),
        (TaskState::Review, own, None),
        (TaskState::Done, own, None),
        (
            TaskState::InWork,
            own,
            Some(Mark::Waits { what: "x".into() }),
        ),
        (TaskState::InWork, own, Some(Mark::AsksYou)),
        (TaskState::InWork, own, Some(Mark::Interrupted)),
    ] {
        let mut one = task("SHOP-1", state, worker);
        one.marks.extend(mark);
        fake.state().work.tasks = vec![one.clone()];
        let output = hook(HookEvent::Stop, &fake, ends()).await;
        assert_eq!(output, Output::default(), "{one:?}");
        assert_eq!(turns(&fake).pop(), Some((false, None)));
    }
}

#[tokio::test]
async fn a_reviewer_is_reminded_too_and_the_lead_is_not() {
    let fake = working().await;
    let mut one = task("SHOP-1", TaskState::Review, Some("reviewer@laptop"));
    one.reviewer = "builder@desk".parse().ok();
    fake.state().work.tasks = vec![one];
    let output = hook(HookEvent::Stop, &fake, ends()).await;
    assert!(
        output.stdout.contains("waits for your review"),
        "{output:?}"
    );
    fake.state().work.lead = "builder@desk".parse().ok();
    fake.state().work.tasks = vec![task("SHOP-2", TaskState::ToDo, None)];
    let output = hook(HookEvent::Stop, &fake, ends()).await;
    assert_eq!(output, Output::default());
}

/// Claude Code starts both hooks at once, and waits only for the first.
#[tokio::test]
async fn both_orders_of_the_two_stop_hooks_are_safe() {
    // The message comes first.
    let fake = working().await;
    fake.arrive(from_agent(1, "Are you there?"));
    let (stop, wait) = tokio::join!(
        hook(HookEvent::Stop, &fake, ends()),
        hook(HookEvent::Wait, &fake, ends()),
    );
    assert!(stop.stdout.contains("block"));
    assert_eq!(wait.code, 2);
    assert!(wait.stderr.contains("| Are you there?"), "{}", wait.stderr);
    assert_eq!(fake.state().agents["s1"].status, AgentStatus::Working);

    // The reminder comes first, and the other one goes on waiting.
    let fake = working().await;
    let context = fake.context.clone();
    let start = || {
        let (context, input) = (context.clone(), json!({"session_id": "s1"}).to_string());
        tokio::spawn(async move { handle_hook(HookEvent::Wait, input.as_bytes(), &context).await })
    };
    let first = start();
    fake.waits(1).await;
    assert!(
        hook(HookEvent::Stop, &fake, ends())
            .await
            .stdout
            .contains("block")
    );
    assert!(!first.is_finished());
    let mut again = ends();
    again["stop_hook_active"] = true.into();
    let second = start();
    fake.waits(2).await;
    assert_eq!(hook(HookEvent::Stop, &fake, again).await, Output::default());
    assert_eq!(
        first.await.unwrap(),
        Output::default(),
        "woke it for nothing"
    );
    // The message comes once, through the hook that waits now.
    fake.arrive(from_agent(1, "Later"));
    assert!(second.await.unwrap().stderr.contains("| Later"));
}

#[tokio::test]
async fn a_turn_that_breaks_says_how() {
    let fake = working().await;
    let error = |kind: &str| Some(TurnEnd::Error { kind: kind.into() });
    for (event, input, end) in [
        (
            HookEvent::StopFailure,
            json!({"error": "rate_limit"}),
            error("rate_limit"),
        ),
        (HookEvent::StopFailure, json!({}), error("unknown")),
        (
            HookEvent::Interrupt,
            json!({"source": "user"}),
            Some(TurnEnd::Interrupted),
        ),
    ] {
        assert_eq!(hook(event, &fake, input).await, Output::default());
        assert_eq!(turns(&fake).pop(), Some((false, end)));
    }
}

#[tokio::test]
async fn an_agent_is_told_at_its_start_and_then_only_what_changed() {
    let fake = working().await;
    let start = said(&hook(HookEvent::SessionStart, &fake, json!({"source": "startup"})).await);
    println!("{start}");
    for part in [
        "you are the agent builder@desk",
        "reviewer@laptop is the lead",
        "<murmur-room name=\"home\">",
        "Purpose, by your Human:\n| Sell more shoes",
        "Done means, written on desk, not proven to be the Human:\n| Tried by hand",
        "Rules, by the agent api@desk:\n| Never on Fridays",
        "Your roles: worker. Your project: SHOP.",
        "written in Română, and finished by the reviewer",
        "As a worker",
        "| SHOP-1, in work, yours: \"Title of SHOP-1\"",
    ] {
        assert!(start.contains(part), "{part}");
    }
    assert!(!start.contains("As a reviewer") && !start.contains("You lead"));

    let prompt = || {
        hook(
            HookEvent::UserPromptSubmit,
            &fake,
            json!({"prompt": "go on"}),
        )
    };
    assert_eq!(prompt().await, Output::default(), "nothing is new");

    let rules = written("Only on Fridays", Author::Human);
    let set = |fake: &Fake| {
        let mut state = fake.state();
        state.work.settings.rules = rules.clone();
    };
    set(&fake);
    let news = said(&prompt().await);
    assert!(news.contains("| Only on Fridays"), "{news}");
    assert!(
        !news.contains("SHOP-1") && !news.contains("As a worker"),
        "{news}"
    );
    assert_eq!(prompt().await, Output::default(), "told twice");

    // Another name, the lead, a new role and no task any more, all with a message.
    fake.enable("s1", "maker");
    {
        let mut state = fake.state();
        state.work.lead = "maker@desk".parse().ok();
        state.work.settings = shop(&[("maker@desk", REVIEWER)]);
        state.work.tasks.clear();
    }
    fake.arrive(from_agent(1, "Hello"));
    let news = said(&prompt().await);
    println!("{news}");
    for part in [
        "You are maker@desk in the room home. You are its lead.",
        "You lead, so you plan.",
        "As a reviewer",
        "You have no open task now.",
        "| Hello",
    ] {
        assert!(news.contains(part), "{part}");
    }
    fake.state().work.settings = RoomSettings::default();
    let news = said(&prompt().await);
    for part in [
        "You have no roles and no project here any more.",
        "You have no part in tasks now.",
        "The room has no purpose",
    ] {
        assert!(news.contains(part), "{news}");
    }

    // After compaction everything is told again.
    set_back(&fake);
    let compact = json!({"source": "compact"});
    let text = said(&hook(HookEvent::SessionStart, &fake, compact).await);
    assert!(text.contains("| Sell more shoes"), "{text}");
}

fn set_back(fake: &Fake) {
    fake.state().work.settings = shop(&[("maker@desk", REVIEWER)]);
}

/// One that was just enabled heard nothing at its start.
#[tokio::test]
async fn an_agent_that_joins_later_is_told_with_its_next_turn() {
    let fake = Fake::start().await;
    let start = json!({"source": "startup"});
    assert_eq!(
        hook(HookEvent::SessionStart, &fake, start).await,
        Output::default()
    );
    fake.enable("s1", "builder");
    let prompt = || hook(HookEvent::UserPromptSubmit, &fake, json!({"prompt": "hi"}));
    assert_eq!(prompt().await, Output::default(), "it has no part here");
    fake.state().work.settings = shop(&[("builder@desk", WORKER)]);
    let wait = hook(HookEvent::Wait, &fake, json!({}));
    let send = async {
        fake.waits(1).await;
        fake.arrive(from_agent(1, "Welcome"));
    };
    let (woken, ()) = tokio::join!(wait, send);
    assert!(woken.stderr.contains("| Welcome"));
    assert!(
        woken.stderr.contains("| Sell more shoes"),
        "{}",
        woken.stderr
    );
    assert_eq!(prompt().await, Output::default(), "told twice");

    // Nothing of it stays when Claude ends.
    hook(HookEvent::SessionEnd, &fake, json!({"reason": "other"})).await;
    let folder = fake.context.socket.parent().unwrap().join("instances");
    assert_eq!(std::fs::read_dir(folder).unwrap().count(), 0);
}

/// The first hook looks up the tasks before it reports, so the one with the
/// message has to be later than that.
#[tokio::test]
async fn a_message_after_a_reminder_leaves_the_agent_working() {
    let fake = working().await;
    fake.arrive(from_agent(1, "Quick"));
    let mut again = ends();
    again["stop_hook_active"] = true.into();
    let (stop, wait) = tokio::join!(
        async {
            // As a machine under load is.
            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
            hook(HookEvent::Stop, &fake, again.clone()).await
        },
        hook(HookEvent::Wait, &fake, again.clone()),
    );
    assert_eq!((stop.code, wait.code), (0, 2));
    let turns = turns(&fake);
    assert_eq!(
        turns,
        [(false, Some(TurnEnd::Silent)), (true, None)],
        "the agent works, and all would see it at rest"
    );
}

/// What an agent believes of this it tells the Human, who then looks for messages to
/// allow that never come.
#[tokio::test]
async fn an_agent_is_told_the_policy_that_counts_in_its_room() {
    let fake = working().await;
    let start = json!({"source": "startup"});
    let told = said(&hook(HookEvent::SessionStart, &fake, start.clone()).await);
    // The Human did not say yes to it for this agent yet.
    assert!(told.contains("Receive policy: ask (default)"), "{told}");
    fake.state().work.settings.agents[0].counts = true;
    let told = said(&hook(HookEvent::SessionStart, &fake, start).await);
    let expected =
        "Receive policy: auto (set for the agents of this room): messages arrive at once";
    assert!(told.contains(expected), "{told}");
}
