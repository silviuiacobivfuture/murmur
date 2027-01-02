//! The other layout of the page, which looks like herdr.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::process::Command;

use common::setup;

fn run(script: &str) {
    let run = Command::new("node")
        .arg(script)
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

#[test]
fn keys_and_buttons_arrange_the_panes() {
    run("tests/herdr.mjs");
}

#[test]
fn every_view_action_and_key_of_the_page_is_in_herdr_too() {
    run("tests/herdr-all.mjs");
}

#[tokio::test]
async fn it_has_an_address_and_a_script_of_its_own() {
    let setup = setup(0).await;
    let cookie = setup.pair().await;
    let page = setup.get("/", &cookie).await;
    let other = setup.get("/herdr", &cookie).await;
    assert_eq!((other.status, &other.body), (200, &page.body));
    assert!(!page.text().contains("herdr"));
    for path in [
        "/herdr.js",
        "/herdr.css",
        "/more.js",
        "/sheets.js",
        "/room.js",
        "/machines.js",
        "/machines.css",
        "/terminal.js",
        "/disk.js",
    ] {
        assert_eq!(setup.get(path, &cookie).await.status, 200, "{path}");
    }
}
