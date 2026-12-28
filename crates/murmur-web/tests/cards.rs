//! Runs the page's cards in Node, with a stand-in for the browser.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::process::Command;

#[test]
fn the_human_can_decide_everything_on_the_page() {
    let folder = env!("CARGO_MANIFEST_DIR");
    let run = Command::new("node")
        .arg("tests/cards.mjs")
        .current_dir(folder)
        .output();
    let output = match run {
        Ok(output) => output,
        // Building murmur does not need Node, but CI must not skip this.
        Err(error) if std::env::var_os("CI").is_none() => {
            eprintln!("skipped, because Node did not start: {error}");
            return;
        }
        Err(error) => panic!("Node did not start: {error}"),
    };
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{said}");
}
