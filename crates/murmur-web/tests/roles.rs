//! Roles, dialogs and work, as a phone asks for them.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{Setup, setup};
use murmur_proto::Request;
use serde_json::{Value, json};

async fn post(setup: &Setup, cookie: &str, path: &str, body: Value) -> (u16, String) {
    let path = format!("/api/{path}");
    let answer = setup.post(&path, cookie, &body.to_string()).await;
    (answer.status, answer.text())
}

fn id() -> Value {
    json!({"author": vec![2; 32], "sequence": 41})
}

fn agent() -> Value {
    json!({"agent": "docs", "machine": "laptop"})
}

#[tokio::test]
async fn a_phone_can_do_everything_about_roles_and_dialogs() {
    let setup = setup(0).await;
    let cookie = setup.pair().await;
    let picks = json!([{"options": [0], "other": "", "notes": ""}]);
    let cursor = "abc";
    for (path, body, expected) in [
        ("role", json!({"role": "main", "to": "laptop"}), 204),
        ("answer", json!({"id": id(), "allow": true}), 204),
        ("cancel", json!({"id": id()}), 204),
        ("order", json!({"order": ["laptop"]}), 204),
        ("start", json!({"machine": "laptop", "folder": null}), 204),
        ("wait", json!({}), 204),
        ("allow", json!({"allowed": true}), 204),
        (
            "dialog",
            json!({"dialog": id(), "reply": {"picks": picks}}),
            204,
        ),
        ("read", json!({"answers": [id()]}), 204),
        (
            "work",
            json!({"agent": agent(), "at": {"after": cursor}, "wait_ms": 5}),
            200,
        ),
        (
            "block",
            json!({"agent": agent(), "cursor": cursor, "block": 0, "offset": 9}),
            200,
        ),
    ] {
        let (status, text) = post(&setup, &cookie, path, body.clone()).await;
        assert_eq!(status, expected, "{path}: {text}");
        let mut body = body;
        body["request"] = "leave".into();
        if expected == 204 {
            assert_eq!(post(&setup, &cookie, path, body).await.0, 400, "{path}");
        }
    }
    let inbox = setup.get("/api/inbox", &cookie).await;
    assert_eq!(inbox.status, 200);
    let asked = setup.daemon.asked();
    assert!(matches!(asked[0], Request::AskRole { .. }));
    assert!(matches!(asked[1], Request::AnswerRole { allow: true, .. }));
}

#[tokio::test]
async fn moving_a_role_needs_the_pin_but_refusing_does_not() {
    let setup = setup(0).await;
    let cookie = setup.pair().await;
    setup.daemon.world.lock().unwrap().pin = Some("1234".into());
    setup.daemon.world.lock().unwrap().status.pin_set = true;
    for (path, body) in [
        ("role", json!({"role": "home", "to": "laptop"})),
        ("answer", json!({"id": id(), "allow": true})),
        ("cancel", json!({"id": id()})),
        ("start", json!({"machine": "laptop", "folder": null})),
    ] {
        let (status, text) = post(&setup, &cookie, path, body).await;
        assert_eq!(status, 409, "{path}: {text}");
        assert!(text.contains("control.locked"), "{path}: {text}");
    }
    assert!(setup.daemon.asked().is_empty());
    // What allows a tool to run needs it as well, and nothing else about dialogs.
    let dialog = |reply| json!({"dialog": id(), "reply": reply});
    let allow = dialog(json!({"allow": true}));
    let (status, text) = post(&setup, &cookie, "dialog", allow.clone()).await;
    assert_eq!(status, 409, "{text}");
    assert!(text.contains("control.locked"), "{text}");
    assert!(setup.daemon.asked().is_empty());
    let picks = json!({"picks": [{"options": [0], "other": "", "notes": ""}]});
    for reply in [json!({"allow": false}), picks] {
        let (status, text) = post(&setup, &cookie, "dialog", dialog(reply)).await;
        assert_eq!(status, 204, "{text}");
    }
    let refuse = json!({"id": id(), "allow": false});
    assert_eq!(post(&setup, &cookie, "answer", refuse).await.0, 204);
    let pin = json!({"pin": "1234"});
    assert_eq!(post(&setup, &cookie, "unlock", pin).await.0, 204);
    let accept = json!({"id": id(), "allow": true});
    assert_eq!(post(&setup, &cookie, "answer", accept).await.0, 204);
    assert_eq!(post(&setup, &cookie, "dialog", allow).await.0, 204);
}
