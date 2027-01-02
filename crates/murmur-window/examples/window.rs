//! Opens the real window against a fake daemon with realistic data:
//!
//!     cargo run -p murmur-window --example window [middle|edge]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "../tests/support/mod.rs"]
mod support;

use murmur_core::render;

fn main() {
    let folder = std::env::temp_dir().join(format!("murmur-window-{}", std::process::id()));
    let socket = folder.join("daemon.sock");
    let daemon = support::Fake::start(socket.clone(), support::data::busy());
    let options = murmur_window::Options {
        socket,
        preferences: Some(folder.join("window.json")),
        downloads: folder.join("downloads"),
        hotkeys: Vec::new(),
        stream: || None,
        copied: || murmur_window::Copied::Nothing,
        key: Default::default(),
    };
    let at = std::env::args().nth(1);
    let at = at.map(|at| match at.as_str() {
        "middle" => murmur_window::At::Middle,
        _ => murmur_window::At::Edge,
    });
    let kept = at.map_or(Ok(()), |at| murmur_window::remember(at, &options));
    let result = kept.and_then(|()| murmur_window::run(options, murmur_window::Wish::Show));
    drop(daemon);
    let _ = std::fs::remove_dir_all(folder);
    if let Err(error) = result {
        eprintln!("{}", render(&error));
        std::process::exit(1);
    }
}
