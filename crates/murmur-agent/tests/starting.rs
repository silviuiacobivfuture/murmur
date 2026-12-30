//! What the hooks of a Claude that starts may hold up.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::time::Duration;

use common::{Fake, from_agent, work::shop};
use murmur_agent::{HookEvent, Output, handle_hook, run_skill};
use murmur_proto::WorkRole;
use serde_json::{Value, json};

async fn wait(fake: &Fake, mut input: Value) -> Output {
    input["session_id"] = "s1".into();
    handle_hook(HookEvent::Wait, input.to_string().as_bytes(), &fake.context).await
}

/// Claude Code without a terminal takes no prompt until this hook has ended.
#[tokio::test]
async fn a_claude_without_a_terminal_is_not_held_up_when_it_starts() {
    let mut fake = Fake::start().await;
    fake.enable("s1", "builder");
    let start = json!({"hook_event_name": "SessionStart", "source": "resume"});
    fake.context.has_terminal = false;
    let waiting = wait(&fake, start.clone());
    let output = tokio::time::timeout(Duration::from_secs(5), waiting).await;
    assert_eq!(output.expect("it holds Claude up"), Output::default());

    // Whoever has a terminal waits from the start, and all others after a turn.
    let stop = json!({"hook_event_name": "Stop"});
    for (count, has_terminal, input) in [(1, true, start), (2, false, stop)] {
        fake.context.has_terminal = has_terminal;
        let waiting = wait(&fake, input);
        let send = async {
            fake.waits(count).await;
            fake.arrive(from_agent(count as u64, "Are you there?"));
        };
        let (output, ()) = tokio::join!(waiting, send);
        assert_eq!(output.code, 2);
    }
}

/// What an agent believes of this it tells the Human, who then looks for messages to
/// allow that never come.
#[tokio::test]
async fn an_agent_is_told_the_policy_that_counts_in_its_room() {
    let fake = Fake::start().await;
    fake.enable("s1", "builder");
    fake.state().work.settings = shop(&[("builder@desk", &[WorkRole::Worker])]);
    let start = json!({"session_id": "s1", "source": "startup"}).to_string();
    let told = async || {
        let start = start.as_bytes();
        let output = handle_hook(HookEvent::SessionStart, start, &fake.context).await;
        output.stdout
    };
    // The Human did not say yes to it for this agent yet.
    let ask = told().await;
    assert!(ask.contains("Receive policy: ask (default)"), "{ask}");
    fake.state().work.settings.agents[0].counts = true;
    let auto = told().await;
    let expected =
        "Receive policy: auto (set for the agents of this room): messages arrive at once";
    assert!(auto.contains(expected), "{auto}");
}

/// For example during an update. It would not be woken before its next turn.
#[tokio::test]
async fn a_turn_that_ends_while_the_daemon_restarts_waits_for_it() {
    let mut fake = Fake::start().await;
    run_skill("builder", &fake.context).await;
    fake.stop().await;
    let context = fake.context.clone();
    let wait = tokio::spawn(async move {
        let input = json!({"session_id": "s1"}).to_string();
        handle_hook(HookEvent::Wait, input.as_bytes(), &context).await
    });
    tokio::time::sleep(Duration::from_millis(400)).await;
    fake.restart().await;
    fake.waits(1).await;
    assert_eq!(
        fake.turns().len(),
        1,
        "it does not know that the agent is there"
    );
    fake.arrive(from_agent(1, "Welcome back"));
    assert_eq!(wait.await.unwrap().code, 2);
}
