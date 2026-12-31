//! What agents did, as a phone asks for it, and as the page shows it.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::process::Command;

use common::{setup, work};
use serde_json::{Value, json};

#[test]
fn the_page_shows_the_work_of_an_agent() {
    let run = Command::new("node")
        .arg("tests/work.mjs")
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output();
    let output = match run {
        Ok(output) => output,
        Err(error) if std::env::var_os("CI").is_none() => {
            eprintln!("skipped, because Node did not start: {error}");
            return;
        }
        Err(error) => panic!("Node did not start: {error}"),
    };
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{said}");
}

#[tokio::test]
async fn reading_needs_the_pin_also_where_the_page_has_its_pass() {
    let setup = setup(0).await;
    let cookie = setup.pair().await;
    setup.daemon.world.lock().unwrap().work = work::sample();
    let agent = json!({"agent": "api-review", "machine": "station"});
    let newest = json!({"agent": agent, "at": "newest"}).to_string();
    let first = setup.post("/api/work", &cookie, &newest).await;
    assert_eq!(first.status, 200);
    let page: Value = serde_json::from_slice(&first.body).unwrap();
    let block = json!({"agent": agent, "cursor": page["older"], "block": 0, "offset": 0});
    let block = block.to_string();
    {
        let mut world = setup.daemon.world.lock().unwrap();
        world.pin = Some("1234".into());
        world.status.pin_set = true;
    }
    let machine = json!({"machine": "station", "about": "warnings"}).to_string();
    let asks = [
        ("/api/work", &newest),
        ("/api/block", &block),
        ("/api/about", &machine),
    ];
    for (path, body) in asks {
        let answer = setup.post(path, &cookie, body).await;
        assert_eq!(answer.status, 409, "{path}");
        assert!(answer.text().contains("control.locked"), "{path}");
    }
    let pin = json!({"pin": "1234"}).to_string();
    assert_eq!(setup.post("/api/unlock", &cookie, &pin).await.status, 204);
    for (path, body) in asks {
        assert_eq!(setup.post(path, &cookie, body).await.status, 200, "{path}");
    }
    let lock = setup.post("/api/lock", &cookie, "{}").await;
    assert_eq!(lock.status, 204);
    let answer = setup.post("/api/work", &cookie, &newest).await;
    assert_eq!(answer.status, 409);
}
