//! What the hooks of a Claude that starts may hold up.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::time::Duration;

use common::{Fake, from_agent};
use murmur_agent::{HookEvent, Output, handle_hook};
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
