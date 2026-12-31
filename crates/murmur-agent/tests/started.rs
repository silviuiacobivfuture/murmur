//! The hooks that only a Claude has that murmur started.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{Fake, JOINS};
use murmur_agent::{HookEvent, Output, handle_hook};
use murmur_proto::{Ask, DialogReply, OWN_PROMPT, Request};
use serde_json::{Value, json};

async fn hook(event: HookEvent, fake: &Fake, mut input: Value) -> Output {
    input["session_id"] = "s1".into();
    handle_hook(event, input.to_string().as_bytes(), &fake.context).await
}

fn bash() -> Value {
    json!({ "tool_name": "Bash", "tool_input": { "command": "touch x" }, "cwd": "/work" })
}

fn decision(output: &Output) -> Value {
    let json: Value = serde_json::from_str(&output.stdout).unwrap();
    let specific = &json["hookSpecificOutput"];
    assert_eq!(specific["hookEventName"], "PermissionRequest");
    specific["decision"].clone()
}

#[tokio::test]
async fn only_an_answer_of_the_human_allows_something() {
    let fake = Fake::start().await;
    fake.enable("s1", "lead");
    fake.state().dialog_ends = Some(Some(DialogReply::Allow(true)));
    let output = hook(HookEvent::Permission, &fake, bash()).await;
    // Once, and as it was asked: nothing else is in it.
    assert_eq!(decision(&output), json!({ "behavior": "allow" }));
    let requests = fake.state().requests.clone();
    let asked = requests.iter().find_map(|request| match request {
        Request::OpenDialog { ask, .. } => Some(ask.clone()),
        _ => None,
    });
    let Some(Ask::Permission(asked)) = asked else {
        panic!("not asked");
    };
    assert_eq!((asked.tool.as_str(), asked.is_cut), ("Bash", false));
    assert!(asked.detail.starts_with("command: touch x\n"), "{asked:?}");

    for (end, reason) in [
        (Some(DialogReply::Allow(false)), "did not allow"),
        (Some(DialogReply::Picks(vec![])), "did not allow"),
        (None, "within 10 minutes"),
    ] {
        fake.state().dialog_ends = Some(end);
        let output = hook(HookEvent::Permission, &fake, bash()).await;
        let decision = decision(&output);
        assert_eq!(decision["behavior"], "deny");
        let why = decision["message"].as_str().unwrap();
        assert!(why.contains(reason), "{why}");
    }
}

#[tokio::test]
async fn a_claude_that_murmur_did_not_start_is_left_alone() {
    let fake = Fake::start().await;
    fake.state().dialog_ends = Some(Some(DialogReply::Allow(true)));
    let output = hook(HookEvent::Permission, &fake, bash()).await;
    assert_eq!(output, Output::default());
    // Questions have a hook of their own.
    fake.enable("s1", "lead");
    let question = json!({ "tool_name": "AskUserQuestion", "tool_input": {} });
    let output = hook(HookEvent::Permission, &fake, question).await;
    assert_eq!(output, Output::default());
}

/// It would wait for ever at a terminal that nobody sees.
#[tokio::test]
async fn without_murmur_it_is_denied() {
    let output = hook(HookEvent::Permission, &Fake::stopped(), bash()).await;
    assert_eq!(decision(&output)["behavior"], "deny");
}

#[tokio::test]
async fn the_new_one_gets_its_handover_once_and_whole() {
    let mut fake = Fake::start().await;
    let input = || json!({ "source": "startup" });
    fake.enable("s1", "lead");
    let text = "x".repeat(6_990) + " the end";
    fake.state()
        .handover_by_key
        .insert("k1".into(), text.clone());
    // A Claude that somebody else started has no key.
    let output = hook(HookEvent::Handover, &fake, input()).await;
    assert_eq!(output, Output::default());
    for (key, works) in [("wrong", false), ("k1", true), ("k1", false)] {
        fake.context.start_key = Some(key.into());
        let output = hook(HookEvent::Handover, &fake, input()).await;
        assert_eq!(!output.stdout.is_empty(), works, "{key}");
        if works {
            let json: Value = serde_json::from_str(&output.stdout).unwrap();
            let context = json["hookSpecificOutput"]["additionalContext"].as_str();
            let context = context.unwrap();
            assert!(context.ends_with(&text));
            assert!(context.contains("lead@desk"), "{context}");
            assert!(context.len() < 10_000, "{}", context.len());
        }
    }
}

/// Its first hook was stopped before it could show anything.
#[tokio::test]
async fn the_first_prompt_brings_a_handover_that_is_still_missing() {
    let mut fake = Fake::start().await;
    fake.enable("s1", "lead");
    let text = "What the one before did.";
    fake.state()
        .handover_by_key
        .insert("k1".into(), text.into());
    fake.context.start_key = Some("k1".into());
    let prompt = json!({ "prompt": format!("{OWN_PROMPT} Go on.") });
    for is_first in [true, false] {
        let output = hook(HookEvent::UserPromptSubmit, &fake, prompt.clone()).await;
        assert_eq!(output.stdout.contains(text), is_first, "{output:?}");
        if is_first {
            let json: Value = serde_json::from_str(&output.stdout).unwrap();
            let event = &json["hookSpecificOutput"]["hookEventName"];
            assert_eq!(event, "UserPromptSubmit");
        }
    }
    assert!(fake.turns().iter().all(|(working, ..)| *working));
    assert_eq!(fake.turns().len(), 2);
}

#[tokio::test]
async fn a_prompt_of_murmur_is_not_one_of_the_human() {
    let fake = Fake::start().await;
    fake.enable("s1", "lead");
    let prompt = json!({ "prompt": format!("{OWN_PROMPT} Go on.") });
    hook(HookEvent::UserPromptSubmit, &fake, prompt).await;
    let (working, by_user, ..) = fake.turns()[0].clone();
    assert!(working && !by_user);
}

/// It learns who it is, as after /murmur, and murmur can restart and end it.
#[tokio::test]
async fn a_new_agent_is_told_who_it_is_at_its_first_hook() {
    let mut fake = Fake::start().await;
    fake.enable("s1", "api");
    fake.context.start_key = Some(JOINS.into());
    fake.context.launcher = Some("7-1".into());
    let output = hook(HookEvent::Handover, &fake, json!({ "source": "startup" })).await;
    let json: Value = serde_json::from_str(&output.stdout).unwrap();
    assert_eq!(json["hookSpecificOutput"]["hookEventName"], "SessionStart");
    let context = json["hookSpecificOutput"]["additionalContext"].as_str();
    assert!(context.unwrap().contains("api@desk"), "{context:?}");
}

/// Its window still asks, so that nothing is decided for the Human.
#[tokio::test]
async fn in_a_window_the_terminal_goes_on_asking_without_murmur() {
    let mut fake = Fake::stopped();
    fake.context.launcher = Some("7-1".into());
    let output = hook(HookEvent::Permission, &fake, bash()).await;
    assert_eq!(output, Output::default());
}
