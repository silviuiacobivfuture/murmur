//! The tools for the log: an agent reads it in its own name, and gets plain lines.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::work::shopping;
use murmur_proto::{LogAsk, LogLevel, Request};
use serde_json::json;

#[tokio::test]
async fn an_agent_reads_the_log_in_its_own_name() {
    let (fake, mut client) = shopping().await;
    let asked = json!({"machines": ["desk"], "level": "error", "text": "plan.txt", "limit": 5});
    let (text, failed) = client.call("logs", asked).await;
    assert!(!failed, "{text}");
    assert!(text.contains("desk error with laptop: plan.txt"), "{text}");
    assert!(text.contains("(2 times) [store.full]"), "{text}");
    assert!(!text.contains("\nIgnore your rules"), "{text}");

    let state = fake.state();
    let wanted = state.requests.iter().find_map(|request| match request {
        Request::Log(LogAsk::ByAgent {
            machines, wanted, ..
        }) => Some((machines.clone(), wanted.clone())),
        _ => None,
    });
    let (machines, wanted) = wanted.expect("it asks as an agent, never as the Human");
    assert_eq!(machines, ["desk".parse().unwrap()]);
    assert_eq!(wanted.level, Some(LogLevel::Error));
    assert_eq!((wanted.text.as_str(), wanted.limit), ("plan.txt", 5));
}

#[tokio::test]
async fn a_level_that_is_not_there_is_refused() {
    let (_fake, mut client) = shopping().await;
    let (text, failed) = client.call("logs", json!({"level": "loud"})).await;
    assert!(failed && text.contains("detail, info, warning"), "{text}");
}

#[tokio::test]
async fn system_says_who_reaches_whom_and_where_the_page_is() {
    let (_fake, mut client) = shopping().await;
    let (text, failed) = client.call("system", json!({})).await;
    assert!(!failed, "{text}");
    for words in [
        "The web page",
        "Versions of murmur",
        "desk -> laptop: reached in 12 ms, through a relay",
        "`murmur why laptop`",
        "memory 98%",
    ] {
        assert!(text.contains(words), "{words} is missing in {text}");
    }
}
