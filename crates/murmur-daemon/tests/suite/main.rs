//! Whole daemons, talking to each other. One program, so that the tests can
//! run at the same time.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "../common/mod.rs"]
mod common;

mod clipboard;
mod daemons;
mod files;
mod fleet;
mod humans;
// Its stand-in for Tailscale is a shell script.
#[cfg(unix)]
mod nets;
mod removal;
mod secrets;
mod sessions;
mod setup;
mod steering;
mod storage;
mod teams;
#[cfg(unix)]
mod unread;
