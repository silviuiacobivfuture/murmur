//! Ctrl+C during a login. It reaches this whole process, so this is the only
//! test in this file.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{Start, World};

#[tokio::test]
async fn ctrl_c_goes_back_to_the_network_from_before() {
    let mut world = World::new();
    // Keeps waiting, so that only murmur can end it.
    let login = format!("kill -INT {}; exec sleep 60", std::process::id());
    world.network(Start::State("Running"), &login);
    world.internet("https://head.example", "");
    world.person(&["n", "y"]);
    let started = std::time::Instant::now();
    assert_eq!(
        world
            .alone(&["setup", "--login-server", "https://head.example"])
            .await,
        130,
        "{}",
        world.shown()
    );
    assert!(started.elapsed().as_secs() < 30);
    assert_eq!(world.calls().last().unwrap(), "switch 0ld1");
    assert!(world.shown().contains("Switching back"));
}
