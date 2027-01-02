//! Limits on the page: only the Human sets them, and what was used can be read.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::setup;
use murmur_proto::{LimitAsk, Request};
use serde_json::{Value, json};

fn sent(asked: &[Request]) -> usize {
    let is_sent = |one: &&Request| matches!(one, Request::Limits(ask) if *ask != LimitAsk::Used);
    asked.iter().filter(is_sent).count()
}

#[tokio::test]
async fn a_limit_needs_the_pin_and_a_signed_in_page() {
    let setup = setup(0).await;
    let cookie = setup.pair().await;
    setup.daemon.world.lock().unwrap().pin = Some("1234".into());
    let path = "/api/asks/limits";
    let set = json!({"ask": "set", "of": "room", "limits": {"minutes": 0}});
    let on =
        json!({"ask": "go_on", "agent": {"agent": "api", "machine": "desk"}, "limit": "minutes"});
    for body in [&set, &on] {
        let answer = setup.post(path, "", &body.to_string()).await;
        assert!(answer.status >= 400, "{}", answer.text());
        let answer = setup.post(path, &cookie, &body.to_string()).await;
        assert!(
            answer.text().contains("control.locked"),
            "{}",
            answer.text()
        );
    }
    assert_eq!(sent(&setup.daemon.asked()), 0);

    let used = json!({"ask": "used"}).to_string();
    let answer = setup.post(path, &cookie, &used).await;
    assert_eq!(answer.status, 200, "{}", answer.text());
    let used: Value = serde_json::from_str(&answer.text()).unwrap();
    assert_eq!(used["room"]["cost"]["micros"], 1_230_000);
    assert_eq!(used["agents"][0]["context"]["window"], 200_000);
}

#[tokio::test]
async fn a_limit_is_sent_as_it_was_typed() {
    let setup = setup(0).await;
    let cookie = setup.pair().await;
    let path = "/api/asks/limits";
    for (limits, is_good) in [
        (json!({"minutes": 60, "week": 0}), true),
        (json!({"minutes": -1}), false),
        (json!({"minutes": "60"}), false),
        (json!({"hours": 1}), false),
    ] {
        let body = json!({"ask": "set", "of": "room", "limits": limits});
        let answer = setup.post(path, &cookie, &body.to_string()).await;
        assert_eq!(answer.status == 204, is_good, "{limits}: {}", answer.text());
    }
    assert_eq!(sent(&setup.daemon.asked()), 1);
}
