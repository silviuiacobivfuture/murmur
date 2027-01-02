//! The lead, dialogs, work and the page itself, as a phone asks for them.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{Setup, setup};
use murmur_proto::{PageAsk, PhoneId, Request};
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
async fn a_phone_can_start_a_lead_and_answer_dialogs() {
    let setup = setup(0).await;
    let cookie = setup.pair().await;
    let picks = json!([{"options": [0], "other": "", "notes": ""}]);
    let cursor = "abc";
    for (path, body, expected) in [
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
    assert!(matches!(asked[0], Request::StartLead { .. }));
}

#[tokio::test]
async fn starting_needs_the_pin_but_refusing_does_not() {
    let setup = setup(0).await;
    let cookie = setup.pair().await;
    setup.daemon.world.lock().unwrap().pin = Some("1234".into());
    setup.daemon.world.lock().unwrap().status.pin_set = true;
    let start = json!({"machine": "laptop", "folder": null});
    let (status, text) = post(&setup, &cookie, "start", start.clone()).await;
    assert_eq!(status, 409, "{text}");
    assert!(text.contains("control.locked"), "{text}");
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
    let pin = json!({"pin": "1234"});
    assert_eq!(post(&setup, &cookie, "unlock", pin).await.0, 204);
    assert_eq!(post(&setup, &cookie, "start", start).await.0, 204);
    assert_eq!(post(&setup, &cookie, "dialog", allow).await.0, 204);
}

/// Which device is kept comes from the cookie, whatever the page says.
#[tokio::test]
async fn a_phone_says_what_should_happen_with_the_page() {
    let setup = setup(0).await;
    let cookie = setup.pair().await;
    let device = PhoneId([9; 16]);
    for body in [
        json!({"ask": "move", "to": "laptop"}),
        json!({"ask": "move", "to": null}),
        json!({"ask": "never", "machine": "laptop", "never": true}),
        json!({"ask": "known", "device": device}),
        json!({"ask": "end_all"}),
    ] {
        let (status, text) = post(&setup, &cookie, "web", body).await;
        assert_eq!(status, 204, "{text}");
    }
    let own = setup.phones.list()[0].id;
    let laptop = || "laptop".parse().unwrap();
    let asked = setup.daemon.asked();
    let expected = [
        PageAsk::Move { to: Some(laptop()) },
        PageAsk::Move { to: None },
        PageAsk::Never {
            machine: laptop(),
            never: true,
        },
        PageAsk::Known { device },
        PageAsk::EndAll { keep: own },
    ];
    assert_eq!(asked, expected.map(Request::Page));
    for bad in [
        json!({"ask": "end_all", "keep": device}),
        json!({"ask": "sign_in", "password": "x", "name": "pixel", "from": "100.64.0.1"}),
        json!({"ask": "move"}),
    ] {
        let (status, text) = post(&setup, &cookie, "web", bad).await;
        assert_eq!(status, 400, "{text}");
    }
    assert_eq!(setup.daemon.asked().len(), 5);
}
