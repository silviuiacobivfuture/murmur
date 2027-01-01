//! Sounds on the page.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::setup;
use murmur_proto::{Request, SoundAsk};
use serde_json::{Value, json};

const PATH: &str = "/api/asks/sounds";

#[tokio::test]
async fn the_page_shows_and_changes_the_sounds() {
    let setup = setup(0).await;
    let cookie = setup.pair().await;
    let ask = async |ask: Value| setup.post(PATH, &cookie, &ask.to_string()).await;
    let shown = ask(json!({"ask": "show"})).await;
    let shown: Value = serde_json::from_str(&shown.text()).unwrap();
    assert_eq!(shown["settings"]["on"], true);
    assert_eq!(shown["plays"]["why"], "used");
    let change = json!({"set": "kind", "kind": "done", "sound": "done"});
    let changed = ask(json!({"ask": "set", "change": change})).await;
    assert_eq!(changed.status, 204, "{}", changed.text());
    let shown = ask(json!({"ask": "show"})).await;
    let shown: Value = serde_json::from_str(&shown.text()).unwrap();
    assert_eq!(shown["settings"]["chosen"]["done"], "done");
    let asked = setup.daemon.asked();
    let set = |one: &&Request| matches!(one, Request::Sounds(SoundAsk::Set { .. }));
    assert_eq!(asked.iter().filter(set).count(), 1);
}

#[tokio::test]
async fn a_page_cannot_be_a_window_or_measure_for_the_machine() {
    let setup = setup(0).await;
    let cookie = setup.pair().await;
    let here = |place: &str| json!({"ask": "here", "place": place, "front": true, "ago": 0});
    for (ask, status) in [
        (here("a1"), 204),
        (here(""), 404),
        (json!({"ask": "desk"}), 404),
        (json!({"ask": "used", "ago": 0}), 404),
    ] {
        let answer = setup.post(PATH, &cookie, &ask.to_string()).await;
        assert_eq!(answer.status, status, "{ask}: {}", answer.text());
    }
}

#[tokio::test]
async fn the_sounds_come_from_the_program_itself() {
    let setup = setup(0).await;
    let cookie = setup.pair().await;
    let sound = setup.get("/sounds/call.wav", &cookie).await;
    assert_eq!(sound.status, 200);
    assert!(sound.body.starts_with(b"RIFF"));
    assert_eq!(setup.get("/sounds/other.wav", &cookie).await.status, 404);
}
