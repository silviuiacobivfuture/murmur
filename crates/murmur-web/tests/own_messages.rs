//! What the Human does with their own messages and with files on their way.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::setup;
use murmur_core::MachineId;
use murmur_proto::{EntryId, MessageAsk, Request, SubagentAsk, TransferAsk};
use serde_json::json;

#[tokio::test]
async fn the_page_asks_the_daemon_for_each_of_them() {
    let setup = setup(0).await;
    let cookie = setup.pair().await;
    let id = EntryId {
        author: MachineId([1; 32]),
        sequence: 7,
    };
    let messages = vec![id];
    for (path, body) in [
        ("takeback", json!({ "messages": messages })),
        ("again", json!({ "messages": messages })),
        ("again", json!({ "messages": messages, "text": "Better" })),
        (
            "tell",
            json!({ "agent": {"agent": "api", "machine": "desk"}, "subagent": "s1", "text": "Stop", "through": true }),
        ),
        ("transfer", json!({ "id": 4, "again": true })),
        ("transfer", json!({ "id": 4, "again": false })),
    ] {
        let path = format!("/api/{path}");
        let answer = setup.post(&path, &cookie, &body.to_string()).await;
        assert!(answer.status < 300, "{path}: {}", answer.text());
    }
    let agent = "api@desk".parse().unwrap();
    let asked = setup.daemon.asked();
    let expected = [
        Request::Messages(MessageAsk::TakeBack {
            messages: messages.clone(),
        }),
        Request::Messages(MessageAsk::Again {
            messages: messages.clone(),
            text: None,
        }),
        Request::Messages(MessageAsk::Again {
            messages,
            text: Some("Better".into()),
        }),
        Request::Subagents(SubagentAsk::Tell {
            agent,
            subagent: "s1".into(),
            text: "Stop".into(),
            through: true,
        }),
        Request::Transfers(TransferAsk::Again { id: 4 }),
        Request::Transfers(TransferAsk::Cancel { id: 4 }),
    ];
    assert_eq!(asked, expected);
}

#[tokio::test]
async fn what_is_not_understood_reaches_nobody() {
    let setup = setup(0).await;
    let cookie = setup.pair().await;
    for (path, body) in [
        ("takeback", json!({ "messages": [], "all": true })),
        ("again", json!({ "text": "x" })),
        (
            "tell",
            json!({ "agent": "api", "subagent": "s", "text": "x" }),
        ),
        ("transfer", json!({ "id": 4 })),
    ] {
        let path = format!("/api/{path}");
        let answer = setup.post(&path, &cookie, &body.to_string()).await;
        assert_eq!(answer.status, 400, "{path}: {}", answer.text());
        let without = setup.post(&path, "", &body.to_string()).await;
        assert!(without.status == 401 || without.status == 403, "{path}");
    }
    assert!(setup.daemon.asked().is_empty());
}

#[tokio::test]
async fn an_error_without_an_entry_has_none_and_only_phones_may_ask() {
    let setup = setup(0).await;
    let cookie = setup.pair().await;
    let body = json!({"code": "no.such_code"}).to_string();
    let answer = setup.post("/api/explain", &cookie, &body).await;
    assert_eq!((answer.status, answer.text().as_str()), (200, "null"));
    for path in ["/api/explain", "/api/clip"] {
        assert_eq!(setup.post(path, "", &body).await.status, 401);
        let more = json!({"code": "a", "text": "a", "files": ["/etc/passwd"]});
        let answer = setup.post(path, &cookie, &more.to_string()).await;
        assert_eq!(answer.status, 400);
    }
    assert!(setup.daemon.asked().is_empty());
}
