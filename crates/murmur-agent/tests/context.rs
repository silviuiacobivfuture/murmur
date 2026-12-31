//! What an agent is told about how to work, and what it can propose.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{
    Fake, from_agent,
    work::{shop, shopping, written},
};
use murmur_agent::{HookEvent, Output, handle_hook};
use murmur_proto::{
    Author, ContextAsk, ContextOf, ContextWay, Request, RoomSettings, Sender, WorkRole,
};
use serde_json::{Value, json};

async fn hook(event: HookEvent, name: &str, fake: &Fake) -> String {
    let input = json!({"session_id": "s1", "hook_event_name": name, "source": "startup",
        "prompt": "go on", "agent_id": "a1", "agent_type": "Explore"});
    said(&handle_hook(event, input.to_string().as_bytes(), &fake.context).await)
}

async fn start(fake: &Fake) -> String {
    hook(HookEvent::Context, "SessionStart", fake).await
}

async fn prompt(fake: &Fake) -> String {
    hook(HookEvent::Context, "UserPromptSubmit", fake).await
}

fn said(output: &Output) -> String {
    if output.stdout.is_empty() {
        return String::new();
    }
    let json: Value = serde_json::from_str(&output.stdout).unwrap();
    let text = json["hookSpecificOutput"]["additionalContext"].as_str();
    text.unwrap().to_owned()
}

async fn told() -> Fake {
    let fake = Fake::start().await;
    fake.enable("s1", "builder");
    let mut state = fake.state();
    state.work.settings = shop(&[("builder@desk", &[WorkRole::Worker])]);
    state.work.global = written("Answer briefly", Author::Human);
    state.work.own = written("You only review Rust", Author::Human);
    drop(state);
    fake
}

fn place(text: &str, part: &str) -> usize {
    text.find(part).unwrap_or_else(|| panic!("{part}: {text}"))
}

#[tokio::test]
async fn an_agent_gets_all_texts_at_its_start_and_then_only_what_changed() {
    let fake = told().await;
    let text = start(&fake).await;
    println!("{text}");
    let places = [
        place(&text, "the later one wins"),
        place(&text, "| Answer briefly"),
        place(&text, "Purpose, by your Human:\n| Sell more shoes"),
        place(&text, "not proven to be the Human:\n| Tried by hand"),
        place(&text, "Rules, by the agent api@desk:\n| Never on Fridays"),
        place(&text, "<murmur-context for=\"builder@desk\">"),
        place(&text, "| You only review Rust"),
    ];
    assert!(places.is_sorted(), "{text}");
    assert_eq!(prompt(&fake).await, "", "nothing is new");

    fake.state().work.own = written("You only review Go", Author::Human);
    let news = prompt(&fake).await;
    assert!(news.contains("| You only review Go"), "{news}");
    assert!(
        !news.contains("Answer briefly") && !news.contains("shoes"),
        "{news}"
    );
    assert_eq!(prompt(&fake).await, "", "told twice");

    fake.state().work.settings = RoomSettings::default();
    fake.state().work.own = written("", Author::Human);
    let news = prompt(&fake).await;
    assert!(news.contains("The room has no purpose"), "{news}");
    assert!(news.contains("no text for you alone any more"), "{news}");
    // After its conversation was made shorter, it hears all again.
    assert!(start(&fake).await.contains("| Answer briefly"));
}

#[tokio::test]
async fn what_is_in_the_system_prompt_is_not_told_again() {
    let mut fake = told().await;
    let read = murmur_proto::ContextTexts {
        global: written("Answer briefly", Author::Human),
        ..Default::default()
    };
    let known = read.parts(9_000)[0].named_mark();
    fake.context.texts.known = Some(format!("{known};room=0"));
    let text = start(&fake).await;
    assert!(!text.contains("Answer briefly"), "{text}");
    assert!(
        text.contains("shoes") && text.contains("review Rust"),
        "{text}"
    );
    fake.state().work.global = written("Answer at length", Author::Human);
    assert!(prompt(&fake).await.contains("| Answer at length"));
    // The system prompt still has one that is gone.
    fake.state().work.global = Default::default();
    let text = start(&fake).await;
    assert!(text.contains("no text for all agents any more"), "{text}");
}

/// Claude Code keeps the plugin with which a session began.
#[tokio::test]
async fn a_session_with_an_old_plugin_gets_the_texts_from_the_other_hooks() {
    let mut fake = told().await;
    let old = hook(HookEvent::SessionStart, "SessionStart", &fake).await;
    assert!(!old.contains("Answer briefly"), "{old}");
    fake.context.texts.is_old_plugin = true;
    let old = hook(HookEvent::SessionStart, "SessionStart", &fake).await;
    assert!(old.contains("you are the agent builder@desk"), "{old}");
    assert!(old.contains("| Answer briefly"), "{old}");
    fake.state().work.global = written("Answer at length", Author::Human);
    let news = hook(HookEvent::UserPromptSubmit, "UserPromptSubmit", &fake).await;
    assert!(news.contains("| Answer at length"), "{news}");
}

#[tokio::test]
async fn a_woken_agent_hears_a_change_or_where_to_read_it() {
    let fake = told().await;
    start(&fake).await;
    for (text, part) in [
        ("Be kind".to_owned(), "| Be kind"),
        (
            "x ".repeat(1_900) + "end",
            "Read them with the tool `context`",
        ),
    ] {
        fake.state().work.settings.rules = written(&text, Author::Human);
        fake.state().work.own = written(&text, Author::Human);
        fake.arrive(from_agent(1, "Hello"));
        let input = json!({"session_id": "s1"}).to_string();
        let woken = handle_hook(HookEvent::Wait, input.as_bytes(), &fake.context).await;
        assert!(woken.stderr.contains(part), "{}", woken.stderr);
        assert!(woken.stderr.contains("| Hello"), "{}", woken.stderr);
    }
    assert!(prompt(&fake).await.contains("x end"), "it still comes");
}

#[tokio::test]
async fn subagents_get_the_texts_only_if_the_human_wants_that() {
    let fake = told().await;
    let begin = || hook(HookEvent::SubagentStart, "SubagentStart", &fake);
    assert_eq!(begin().await, "");
    fake.state().work.subagents = true;
    let text = begin().await;
    assert!(
        text.contains("| Answer briefly") && text.contains("review Rust"),
        "{text}"
    );
}

#[tokio::test]
async fn an_agent_reads_all_and_proposes_but_changes_nothing() {
    let (fake, mut client) = shopping().await;
    let long = "x ".repeat(1_990) + "end";
    fake.state().work.global = written(&long, Author::Human);
    fake.state().work.own = written(&long, Author::Human);
    fake.state().work.settings.rules = written(&long, Author::Human);
    let (text, is_error) = client.call("context", json!({})).await;
    assert!(!is_error && !text.contains("(cut"), "{text}");
    assert_eq!(text.matches("x end").count(), 3);

    let ask = json!({"of": "room", "way": "add", "text": "Run the tests", "why": ""});
    let (text, is_error) = client.call("context_propose", ask.clone()).await;
    assert!(is_error, "{text}");
    let mut ask = ask;
    ask["why"] = "They failed twice".into();
    let (text, is_error) = client.call("context_propose", ask).await;
    assert!(!is_error && text.contains("did not change yet"), "{text}");
    let last = fake.state().requests.last().cloned().unwrap();
    assert_eq!(
        last,
        Request::Context(ContextAsk::Propose {
            from: Sender::Agent("builder".parse().unwrap()),
            of: ContextOf::Room,
            way: ContextWay::Add,
            text: "Run the tests".into(),
            why: "They failed twice".into(),
        })
    );
}
