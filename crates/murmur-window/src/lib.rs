//! The native window of murmur. It is a client of the daemon like any other:
//! it shows what the daemon reports and asks it for every change.
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

mod action;
mod actions;
mod app;
mod backup;
mod board;
pub mod cards;
mod chrome;
mod control;
mod drafts;
mod driving;
mod dropping;
mod error;
mod flow;
mod format;
#[doc(hidden)]
pub mod gallery;
mod given;
mod going;
mod gone;
mod herdr;
mod history;
mod i3;
mod icons;
mod inbox;
mod keys;
mod kit;
mod link;
mod loaded;
mod logs;
mod look;
mod looks;
mod machines;
mod manage;
mod model;
mod motion;
mod moving;
mod names;
mod native;
mod navigation;
mod net_list;
mod notices;
mod outbox;
mod overlays;
mod own;
mod pending;
mod people;
mod persons;
mod place;
mod pointer;
mod prefs;
mod reads;
mod results;
mod rooms;
mod router;
mod router_talk;
mod screen;
mod secrets;
mod seek;
mod setup;
mod share;
mod shell;
mod single;
mod sounds;
mod starting;
mod target;
mod text;
mod texts;
mod theme;
mod threads;
mod top;
mod view;
mod viewer;
mod views;
mod ways;
mod whose;
mod window;
mod work;
mod work_link;

use std::path::PathBuf;

pub use app::App;
pub use eframe::egui;
pub use error::WindowError;
#[doc(hidden)]
pub use herdr::use_own_fonts_only;
pub use i3::is_running as i3_is_running;
pub use prefs::At;
pub use single::Wish;
pub use target::Key;
#[doc(hidden)]
pub use view::View;
pub use window::{CLASS, Outcome, is_possible, remember, run};

/// What is on the clipboard of the system, apart from a text.
pub enum Copied {
    Files(Vec<PathBuf>),
    /// As a PNG file.
    Picture(Vec<u8>),
    Nothing,
}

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
    /// What to know about these, if Moonlight or Sunshine is used here. It can take a moment.
    pub stream: fn() -> Option<String>,
    /// Reads the clipboard of the system, where the toolkit of the window finds nothing.
    pub copied: fn() -> Copied,
    /// Whether the window is logged in from the start, and who else keeps that.
    pub key: Key,
}
