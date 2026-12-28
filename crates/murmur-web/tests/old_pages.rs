//! A browser can keep a page of 0.3.0 for a while, and it still asks this server.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::setup;
use serde_json::{Value, json};

#[tokio::test]
async fn a_page_from_before_can_still_choose_who_leads() {
    let setup = setup(0).await;
    let cookie = setup.pair().await;
    let agent = json!({"agent": {"agent": "docs", "machine": "laptop"}});
    for (index, path) in ["/api/orchestrator", "/api/lead"].into_iter().enumerate() {
        let answer = setup.post(path, &cookie, &agent.to_string()).await;
        assert_eq!(answer.status, 204, "{}", answer.text());
        let asked = serde_json::to_value(&setup.daemon.asked()[index]).unwrap();
        let agent = json!({"agent": "docs", "machine": "laptop"});
        assert_eq!(
            asked,
            json!({"request": "set_orchestrator", "agent": agent})
        );
    }
}

#[tokio::test]
async fn a_page_from_before_reads_the_names_and_codes_that_it_knows() {
    let setup = setup(0).await;
    let cookie = setup.pair().await;
    let answer = setup.get("/api/status", &cookie).await;
    let told: Value = serde_json::from_slice(&answer.body).unwrap();
    for name in ["session", "sessions", "orchestrator"] {
        assert!(told["status"].get(name).is_some(), "{name}: {told}");
    }
    // It goes to another one when it hears this.
    let nowhere = "0123456789abcdef0123456789abcdef";
    for path in ["status", "events", "history"] {
        let path = format!("/api/{nowhere}/{path}");
        let gone = setup.get(&path, &cookie).await;
        assert_eq!(gone.status, 409, "{path}");
        let gone: Value = serde_json::from_slice(&gone.body).unwrap();
        assert_eq!(gone["code"], "session.unknown", "{path}");
    }
}
