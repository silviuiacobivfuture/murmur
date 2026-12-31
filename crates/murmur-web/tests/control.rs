//! Another machine is set from the page: the groups `control`, `start` and `ssh`.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::setup;
use murmur_proto::{ControlAsk, Request, Sender, StartAsk};
use serde_json::{Value, json};

fn popups() -> Value {
    json!({
        "ask": "do",
        "machine": "desk",
        "change": {"request": "set_popups", "popups": "off"},
    })
}

#[tokio::test]
async fn a_change_for_another_machine_needs_the_pin_of_the_room() {
    let setup = setup(0).await;
    let cookie = setup.pair().await;
    let body = popups().to_string();
    {
        let mut world = setup.daemon.world.lock().unwrap();
        world.pin = Some("1234".into());
        world.status.pin_set = true;
    }
    let answer = setup.post("/api/asks/control", &cookie, &body).await;
    assert_eq!(answer.status, 409);
    assert!(answer.text().contains("control.locked"));
    assert!(setup.daemon.asked().is_empty());
    let pin = json!({"pin": "1234"}).to_string();
    assert_eq!(setup.post("/api/unlock", &cookie, &pin).await.status, 204);
    let answer = setup.post("/api/asks/control", &cookie, &body).await;
    assert_eq!(answer.status, 200, "{}", answer.text());
    let shown: Value = serde_json::from_slice(&answer.body).unwrap();
    assert_eq!(shown["result"], "warns");
    let asked = setup.daemon.asked();
    let is_it = |request: &Request| {
        matches!(request, Request::Control(ControlAsk::Do { machine, .. })
            if machine.as_str() == "desk")
    };
    assert!(asked.iter().any(is_it), "{asked:?}");
}

#[tokio::test]
async fn the_page_speaks_for_the_human_and_not_for_programs() {
    let setup = setup(0).await;
    let cookie = setup.pair().await;
    let wish = json!({
        "ask": "wish", "machine": "desk", "from": {"agent": "docs"}, "name": null, "why": "w",
    });
    let answer = setup
        .post("/api/asks/start", &cookie, &wish.to_string())
        .await;
    assert_eq!(answer.status, 200, "{}", answer.text());
    let asked = setup.daemon.asked();
    assert!(matches!(
        &asked[0],
        Request::Start(StartAsk::Wish {
            from: Sender::User,
            ..
        })
    ));
    let before = asked.len();
    for (group, ask) in [
        ("start", json!({"ask": "take", "id": "1"})),
        ("start", json!({"ask": "ran", "id": "1", "failure": null})),
        ("start", json!({"ask": "desktop", "terminal": null})),
        (
            "ssh",
            json!({"ask": "connect", "machine": "desk", "key": "k"}),
        ),
        ("ssh", json!({"ask": "close", "machine": "desk", "id": "1"})),
    ] {
        let path = format!("/api/asks/{group}");
        let answer = setup.post(&path, &cookie, &ask.to_string()).await;
        assert_ne!(answer.status, 200, "{ask}");
    }
    assert_eq!(setup.daemon.asked().len(), before);
}

/// Each of them comes through as it is, and what comes back is readable for the page.
#[tokio::test]
async fn all_that_the_settings_of_a_machine_ask_comes_through() {
    let setup = setup(0).await;
    let cookie = setup.pair().await;
    let asks = [
        json!({"ask": "look", "machine": "desk"}),
        json!({"ask": "bring", "machine": "desk", "into": "shop", "name": null, "password": "p"}),
        json!({"ask": "allow", "machine": "desk", "allowed": true, "password": "p"}),
        json!({"ask": "permits"}),
        json!({
            "ask": "permit", "machine": "desk", "allowed": true, "parts": ["control", "ssh"],
            "folders": {"any": true, "list": []}, "password": "p",
        }),
        json!({"ask": "permit", "machine": "desk", "allowed": false}),
        json!({"ask": "not_now"}),
        json!({"ask": "keep", "machine": "desk", "id": "1"}),
        json!({"ask": "waiting"}),
        json!({"ask": "take_back", "id": "1"}),
    ];
    let mut results = Vec::new();
    for ask in &asks {
        let body = ask.to_string();
        let answer = setup.post("/api/asks/control", &cookie, &body).await;
        assert!(
            matches!(answer.status, 200 | 204),
            "{ask}: {}",
            answer.text()
        );
        let shown = serde_json::from_slice::<Value>(&answer.body).unwrap_or_default();
        results.push(shown["result"].as_str().unwrap_or_default().to_owned());
    }
    assert_eq!(results[3], "permits");
    assert_eq!(results[4], "permitted");
    let asked = setup.daemon.asked();
    let came = asked.iter().filter_map(|request| match request {
        Request::Control(ask) => Some(ask.clone()),
        _ => None,
    });
    let expected = asks.map(|ask| serde_json::from_value::<ControlAsk>(ask).unwrap());
    assert_eq!(came.collect::<Vec<_>>(), expected);
}

#[tokio::test]
async fn without_the_pin_no_machine_is_opened() {
    let setup = setup(0).await;
    let cookie = setup.pair().await;
    {
        let mut world = setup.daemon.world.lock().unwrap();
        world.pin = Some("1234".into());
        world.status.pin_set = true;
    }
    let ask = json!({"ask": "permit", "machine": "desk", "allowed": true});
    let body = ask.to_string();
    let answer = setup.post("/api/asks/control", &cookie, &body).await;
    assert_eq!(answer.status, 409);
    assert!(answer.text().contains("control.locked"));
    assert!(setup.daemon.asked().is_empty());
}
