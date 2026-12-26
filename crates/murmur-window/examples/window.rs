//! Opens the real window against a fake daemon with realistic data:
//!
//!     cargo run -p murmur-window --example window
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "../tests/support/mod.rs"]
mod support;

use murmur_core::render;

fn main() {
    let folder = std::env::temp_dir().join(format!("murmur-window-{}", std::process::id()));
    let socket = folder.join("daemon.sock");
    let daemon = support::Fake::start(socket.clone(), support::data::busy());
    let result = murmur_window::run(
        murmur_window::Options {
            socket,
            preferences: Some(folder.join("window.json")),
            downloads: folder.join("downloads"),
            hotkeys: Vec::new(),
        },
        murmur_window::Wish::Show,
    );
    drop(daemon);
    let _ = std::fs::remove_dir_all(folder);
    if let Err(error) = result {
        eprintln!("{}", render(&error));
        std::process::exit(1);
    }
}
