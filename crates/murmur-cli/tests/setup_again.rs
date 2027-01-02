//! Setup on a machine where murmur is there already.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{World, daemon, status};

/// A daemon of the version from before would not know the steps.
#[tokio::test]
async fn an_older_murmur_is_started_again_only_after_a_yes() {
    for (answer, is_restarted) in [("y", true), ("n", false)] {
        let mut world = World::new();
        world.person(&[answer]);
        let mut old = status();
        old.version = "0.1.0".into();
        let code = world.run(&["setup"], daemon(old, vec![])).await;
        assert_eq!(code, 0, "{}", world.err.text());
        let log = world.commands.lock().unwrap().join("\n");
        assert_eq!(log.contains("restart"), is_restarted, "{log}");
        assert_eq!(world.met(), ["old_version"]);
        let shown = world.err.text();
        assert!(shown.contains("An older version of murmur runs"), "{shown}");
    }
}

/// Somebody stopped after the room was there. Setup does not begin from the start.
#[tokio::test]
async fn setup_goes_on_at_the_step_where_it_was_stopped() {
    let mut world = World::new();
    world.person(&[]);
    let mut now = status();
    now.guide = Some(murmur_proto::GuideFacts::default());
    let code = world.run(&["setup"], daemon(now, vec![])).await;
    let shown = world.err.text();
    assert_eq!(code, 0, "{shown}");
    assert!(shown.contains("Step 3 of 3"), "{shown}");
    assert!(!shown.contains("Step 1") && !shown.contains("Step 2"));
}
