//! The native window of murmur. It is a client of the daemon like any other:
//! it shows what the daemon reports and asks it for every change.
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

mod action;
mod app;
mod control;
mod error;
mod history;
mod i3;
mod icons;
mod kit;
mod link;
mod loaded;
mod look;
mod model;
mod names;
mod outbox;
mod overlays;
mod pointer;
mod prefs;
mod results;
mod shell;
mod text;
mod theme;
mod threads;
mod views;
mod window;

use std::path::PathBuf;

pub use app::App;
pub use error::WindowError;
pub use i3::is_running as i3_is_running;
pub use window::{CLASS, Outcome, run};

/// Where the window finds and keeps things.
#[derive(Debug, Clone)]
pub struct Options {
    /// The daemon's local socket, usually `murmur_client::default_path()`.
    pub socket: PathBuf,
    /// The file for the window's own settings. `None` keeps them in memory.
    pub preferences: Option<PathBuf>,
    /// Where received files are saved until the Human chooses another folder.
    pub downloads: PathBuf,
    /// Hotkeys that work outside the window, with what they do. Empty if they
    /// are not set up.
    pub hotkeys: Vec<(String, &'static str)>,
}
