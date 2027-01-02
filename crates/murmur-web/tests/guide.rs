//! What the page is given about the setup of the room. It is kept in `guide.json`, which
//! the test of the page draws, so that the page shows the same words as the others.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{guided, setup};
use serde_json::{Map, Value, json};

const KEPT: &str = "tests/guide.json";

#[tokio::test]
async fn the_page_gets_the_finished_list() {
    let setup = setup(0).await;
    let cookie = setup.pair().await;
    let guide = async || {
        let answer = setup.get("/api/status", &cookie).await;
        serde_json::from_slice::<Value>(&answer.body).unwrap()["guide"].take()
    };
    // An older murmur does not know what is done.
    assert_eq!(guide().await, Value::Null);
    let mut all = Map::new();
    for stage in guided::STAGES.into_iter().chain(guided::WITHOUT_ROOM) {
        let world = setup.daemon.world.clone();
        assert!(guided::play(stage, &mut world.lock().unwrap().status));
        all.insert(stage.into(), guide().await);
    }
    let found = serde_json::to_string_pretty(&all).unwrap() + "\n";
    // `WRITE=1 cargo test -p murmur-web --test guide` after a change of the words.
    if std::env::var_os("WRITE").is_some() {
        std::fs::write(KEPT, &found).unwrap();
    }
    assert_eq!(found, std::fs::read_to_string(KEPT).unwrap());
}

#[tokio::test]
async fn hiding_and_skipping_are_kept_by_the_daemon() {
    let setup = setup(0).await;
    let cookie = setup.pair().await;
    guided::play("empty", &mut setup.daemon.world.lock().unwrap().status);
    let body = json!({ "ask": "set_guide", "hidden": true, "skipped": ["machines"] });
    let answer = setup
        .post("/api/asks/arrange", &cookie, &body.to_string())
        .await;
    assert!(answer.status < 300, "{}", answer.text());
    let kept = setup.daemon.world.lock().unwrap().status.guide.clone();
    let kept = kept.unwrap();
    assert!(kept.hidden);
    assert_eq!(kept.skipped, [murmur_proto::Step::Machines]);
}
