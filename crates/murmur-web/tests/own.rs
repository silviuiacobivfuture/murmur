//! The murmur password and the machines of the Human, asked for by the page.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{Setup, http::Answer, nets::PASSWORD, own, setup};
use murmur_proto::{LoginAsk, Request};
use serde_json::{Value, json};

async fn ask(setup: &Setup, cookie: &str, body: Value) -> Answer {
    setup
        .post("/api/asks/login", cookie, &body.to_string())
        .await
}

async fn signed_in() -> (Setup, String) {
    let setup = setup(0).await;
    own::worries(
        &mut setup.daemon.world.lock().unwrap().status,
        1_900_000_000_000,
    );
    let cookie = setup.pair().await;
    (setup, cookie)
}

/// They signed in once, and a lost one must not have the login of the Human.
#[tokio::test]
async fn the_page_neither_logs_in_nor_out() {
    let (setup, cookie) = signed_in().await;
    for body in [
        json!({"ask": "key"}),
        json!({"ask": "use", "key": "k"}),
        json!({"ask": "out"}),
        json!({"ask": "out", "everywhere": true}),
    ] {
        let answer = ask(&setup, &cookie, body.clone()).await;
        assert!(
            answer.text().contains("web.not_offered"),
            "{body}: {}",
            answer.text()
        );
    }
    assert_eq!(setup.daemon.asked(), []);
}

#[tokio::test]
async fn a_machine_goes_everywhere_with_the_password_alone() {
    let (setup, cookie) = signed_in().await;
    let remove = |password| json!({"ask": "remove", "machine": "laptop", "password": password});
    let wrong = ask(&setup, &cookie, remove("a guess")).await;
    assert!(wrong.text().contains("pair.rejected"), "{}", wrong.text());
    let done = ask(&setup, &cookie, remove(PASSWORD)).await;
    assert_eq!(done.status, 200, "{}", done.text());
    let reply: Value = serde_json::from_slice(&done.body).unwrap();
    assert_eq!(reply["missed"], json!(["client"]));
    // The password is in no answer, and in no status after it.
    let status = setup.get("/api/status", &cookie).await;
    for answer in [&done, &status] {
        assert!(!answer.text().contains(PASSWORD));
    }
    assert!(status.text().contains(r#""counts_at":1900000000000"#));
}

/// Somebody took the computer. The page is what is left, and its room may have a PIN.
#[tokio::test]
async fn a_new_password_is_stopped_without_the_pin() {
    let (setup, cookie) = signed_in().await;
    {
        let mut world = setup.daemon.world.lock().unwrap();
        world.pin = Some("4711".into());
        world.status.pin_set = true;
    }
    let answer = ask(&setup, &cookie, json!({"ask": "stop"})).await;
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(setup.daemon.asked(), [Request::Login(LoginAsk::Stop)]);
}
