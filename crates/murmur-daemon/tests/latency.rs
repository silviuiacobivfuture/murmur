#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::time::Instant;

use common::{items, pair};
use murmur_core::Policy;
use murmur_proto::{Request, Scope, Sender};

const ROUNDS: usize = 200;

/// Full path: client, daemon, signed and stored log entry, network, second
/// daemon, stored again, policy, waiting client. Prints the result; the limit
/// only catches gross regressions, since computers differ.
#[tokio::test(flavor = "multi_thread")]
async fn a_message_reaches_a_waiting_agent_quickly() {
    let (a, b) = pair().await;
    b.enable("sb", "Two").await;
    let auto = Request::SetPolicy {
        scope: Scope::Machine("beta".parse().unwrap()),
        policy: Some(Policy::Auto),
    };
    a.loosen(&[&b], &[auto]).await;
    a.until("beta's agent", |s| {
        s.machines.iter().any(|m| !m.agents.is_empty())
    })
    .await;
    let (mut sender, mut receiver) = (a.client().await, b.client().await);
    let mut samples = Vec::with_capacity(ROUNDS);
    for _ in 0..ROUNDS {
        let wait = Request::Wait {
            claude_session: "sb".into(),
        };
        let send = Request::Send {
            from: Sender::User,
            to: "two@beta".parse().unwrap(),
            text: "ping".into(),
            files: vec![],
            reply_to: None,
            next: String::new(),
            together: false,
            why: String::new(),
        };
        let started = Instant::now();
        let (sent, received) = tokio::join!(sender.request(&send), receiver.request(&wait));
        samples.push(started.elapsed());
        sent.unwrap();
        assert_eq!(items(received.unwrap()).len(), 1);
    }
    samples.sort_unstable();
    let (p50, p99) = (samples[ROUNDS / 2], samples[ROUNDS * 99 / 100]);
    println!("agent to agent: p50 {p50:?}, p99 {p99:?}");
    assert!(p50.as_millis() < 250, "p50 is {p50:?}");
}
