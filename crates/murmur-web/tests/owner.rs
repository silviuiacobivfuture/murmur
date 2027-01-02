//! What decides who has access, with and without a PIN.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{Setup, nets::PASSWORD, setup};
use murmur_proto::{Limits, LoginAsk, PhoneId, Request, Secret};
use serde_json::{Value, json};

async fn post(setup: &Setup, cookie: &str, path: &str, body: Value) -> (u16, String) {
    let path = format!("/api/{path}");
    let answer = setup.post(&path, cookie, &body.to_string()).await;
    (answer.status, answer.text())
}

async fn unlocked(setup: &Setup, cookie: &str) -> bool {
    let status = setup.get("/api/status", cookie).await;
    let status: Value = serde_json::from_slice(&status.body).unwrap();
    status["unlocked"] == true
}

const LIMITS: &str = r#"{"messages": 10, "clips": null, "bytes": 5}"#;

#[tokio::test]
async fn without_a_pin_everything_offered_works() {
    let setup = setup(0).await;
    let cookie = setup.pair().await;
    let limits: Value = serde_json::from_str(LIMITS).unwrap();
    for (path, body) in [
        ("remove", json!({"machine": "studio", "password": PASSWORD})),
        ("revoke", json!({"phone": "old"})),
        ("page", json!({"enabled": true})),
        ("limits", limits),
        ("space", json!({"space": 7, "automatic": 3})),
    ] {
        let (status, text) = post(&setup, &cookie, path, body).await;
        assert_eq!(status, 204, "{path}: {text}");
    }
    let asked = setup.daemon.asked();
    let machine = "studio".parse().unwrap();
    // The password goes first, on the same connection.
    let password = Secret(PASSWORD.into());
    let once = true;
    let typed = Request::Login(LoginAsk::In { password, once });
    assert_eq!(asked[..2], [typed, Request::RemoveMachine { machine }]);
    let limits = Limits {
        messages: Some(10),
        clips: None,
        bytes: Some(5),
    };
    assert_eq!(asked[4], Request::SetLimits { limits });
    let limits = murmur_proto::FileLimits {
        space: 7,
        automatic: 3,
    };
    assert_eq!(asked[5], Request::SetFileLimits { limits });
    let storage = setup.get("/api/storage", &cookie).await;
    let storage: Value = serde_json::from_slice(&storage.body).unwrap();
    assert_eq!(storage["limits"]["messages"], 10);

    let address = setup.get("/api/address", &cookie).await;
    let code: Value = serde_json::from_slice(&address.body).unwrap();
    assert_eq!(code["url"], format!("http://{}/", setup.host));
    let lines = code["code"].as_array().unwrap();
    assert!(
        lines
            .iter()
            .all(|line| line.as_str().unwrap().len() == lines.len())
    );
}

#[tokio::test]
async fn a_pin_protects_access_but_not_everyday_answers() {
    let setup = setup(0).await;
    let cookie = setup.pair().await;
    let set = json!({"current": null, "new": "1234", "password": "some words"});
    assert_eq!(post(&setup, &cookie, "pin", set).await.0, 204);
    // The daemon checks the password.
    let secret = |text: &str| Some(Secret(text.into()));
    let set = Request::SetPin {
        current: None,
        new: secret("1234"),
        password: secret("some words"),
    };
    assert!(setup.daemon.asked().contains(&set));
    assert!(unlocked(&setup, &cookie).await, "it was just chosen");
    assert_eq!(post(&setup, &cookie, "lock", json!({})).await.0, 204);
    assert!(!unlocked(&setup, &cookie).await);

    let hello = json!({"to": "docs@laptop", "text": "hi", "reply_to": null});
    assert_eq!(post(&setup, &cookie, "send", hello).await.0, 200);
    for (path, body) in [
        ("revoke", json!({"phone": "pixel"})),
        ("page", json!({"enabled": false})),
        ("limits", serde_json::from_str(LIMITS).unwrap()),
        ("web", json!({"ask": "move", "to": "laptop"})),
        (
            "web",
            json!({"ask": "never", "machine": "laptop", "never": true}),
        ),
        ("web", json!({"ask": "known", "device": PhoneId([9; 16])})),
        ("web", json!({"ask": "end_all"})),
    ] {
        let (status, text) = post(&setup, &cookie, path, body).await;
        assert_eq!(status, 409, "{path}");
        assert!(text.contains("control.locked"), "{path}: {text}");
    }
    let (_, text) = post(&setup, &cookie, "unlock", json!({"pin": "1"})).await;
    assert!(text.contains("control.wrong_pin"));
    assert!(!unlocked(&setup, &cookie).await);
    let unlock = json!({"pin": "1234"});
    assert_eq!(post(&setup, &cookie, "unlock", unlock).await.0, 204);
    assert!(unlocked(&setup, &cookie).await);
    let revoke = json!({"phone": "pixel"});
    assert_eq!(post(&setup, &cookie, "revoke", revoke).await.0, 204);
}

/// Whoever holds an unlocked phone sends nobody away.
#[tokio::test]
async fn whoever_sends_a_machine_or_a_human_away_types_the_password_each_time() {
    let setup = setup(0).await;
    let cookie = setup.pair().await;
    for (path, name) in [("remove", "machine"), ("exclude", "human")] {
        let mut body = json!({ name: "bob" });
        for (password, code) in [
            (None, "login.password"),
            (Some("a guess"), "pair.rejected"),
            (Some(PASSWORD), ""),
            (None, "login.password"),
        ] {
            body["password"] = json!(password);
            let (status, text) = post(&setup, &cookie, path, body.clone()).await;
            assert_eq!(status == 204, code.is_empty(), "{path}: {text}");
            assert!(text.contains(code) && !text.contains("a guess"), "{text}");
        }
    }
}

/// From a phone too, because the password shows who asks.
#[tokio::test]
async fn a_forgotten_pin_is_replaced_with_the_room_password() {
    let setup = setup(0).await;
    let cookie = setup.pair().await;
    let set = json!({"current": null, "new": "1234", "password": "some words"});
    assert_eq!(post(&setup, &cookie, "pin", set).await.0, 204);
    assert_eq!(post(&setup, &cookie, "lock", json!({})).await.0, 204);
    let forgot = |password: &str| json!({"current": null, "new": "5678", "password": password, "forgot": true});
    let (_, text) = post(&setup, &cookie, "pin", forgot("a guess")).await;
    assert!(text.contains("pair.rejected"), "{text}");
    assert!(!unlocked(&setup, &cookie).await);
    // Without a password it is a change, which needs the PIN of now.
    let none = json!({"current": null, "new": "5678", "forgot": true});
    assert_ne!(post(&setup, &cookie, "pin", none).await.0, 204);
    let right = forgot(common::nets::PASSWORD);
    assert_eq!(post(&setup, &cookie, "pin", right).await.0, 204);
    assert!(unlocked(&setup, &cookie).await, "it was just chosen");
    assert_eq!(post(&setup, &cookie, "lock", json!({})).await.0, 204);
    let unlock = json!({"pin": "5678"});
    assert_eq!(post(&setup, &cookie, "unlock", unlock).await.0, 204);
}

#[tokio::test]
async fn unlocking_is_for_one_phone_until_it_is_revoked() {
    let setup = setup(0).await;
    let cookie = setup.pair().await;
    let other = setup.pair().await;
    setup.daemon.world.lock().unwrap().pin = Some("1234".into());
    let unlock = json!({"pin": "1234"});
    assert_eq!(post(&setup, &cookie, "unlock", unlock).await.0, 204);
    assert!(!unlocked(&setup, &other).await);
    let move_it = |cookie| post(&setup, cookie, "web", json!({"ask": "move", "to": null}));
    assert_eq!(move_it(&other).await.0, 409);
    assert_eq!(move_it(&cookie).await.0, 204);

    // The next phone with this name has not given the PIN.
    setup.phones.revoke(&"pixel".parse().unwrap()).unwrap();
    assert_eq!(move_it(&cookie).await.0, 401);
    let next = setup.pair().await;
    assert!(!unlocked(&setup, &next).await);
    assert_eq!(move_it(&next).await.0, 409);
}

#[tokio::test]
async fn a_pin_that_was_changed_elsewhere_locks_the_page() {
    let mut setup = setup(0).await;
    let cookie = setup.pair().await;
    setup.daemon.world.lock().unwrap().pin = Some("1234".into());
    let unlock = json!({"pin": "1234"});
    assert_eq!(post(&setup, &cookie, "unlock", unlock).await.0, 204);
    // The connection ends with the daemon, and its unlocking with it.
    setup.daemon.pause().await;
    setup.daemon.resume().await;
    let limits: Value = serde_json::from_str(LIMITS).unwrap();
    let (status, _) = post(&setup, &cookie, "limits", limits.clone()).await;
    assert_ne!(status, 204);
    assert!(!unlocked(&setup, &cookie).await);
    let (_, text) = post(&setup, &cookie, "limits", limits).await;
    assert!(text.contains("control.locked"), "{text}");
}

#[tokio::test]
async fn nets_are_changed_with_the_room_password_and_nothing_else() {
    let setup = setup(0).await;
    let cookie = setup.pair().await;
    let nets = setup.get("/api/nets", &cookie).await;
    let nets: Value = serde_json::from_slice(&nets.body).unwrap();
    assert_eq!(nets["session"], "home");
    let change = json!({"change": "move", "net": "work"});
    let ask = |password: &str| json!({"change": change, "password": password});
    let (status, text) = post(&setup, &cookie, "nets", ask("a guess")).await;
    assert_ne!(status, 204);
    assert!(text.contains("pair.rejected") && !text.contains("a guess"));
    let (status, _) = post(&setup, &cookie, "nets", json!({"change": change})).await;
    assert_eq!(status, 400);
    assert_eq!(setup.daemon.asked(), []);
    let password = "correct horse battery";
    let (status, text) = post(&setup, &cookie, "nets", ask(password)).await;
    assert_eq!(status, 204, "{text}");
    let net = "work".parse().unwrap();
    let expected = Request::ChangeNets {
        change: murmur_proto::NetChange::Move { net },
        password: murmur_proto::Secret(password.into()),
    };
    assert_eq!(setup.daemon.asked(), [expected]);
}
