//! murmur's desktop integration: clipboard, notifications, cursor badge,
//! hotkeys and the i3 status bar.
//!
//! Nothing here needs a display to build or load. Calls block, so run them on a
//! blocking thread.

#[cfg(target_os = "linux")]
pub mod badge;
pub mod bar;
pub mod clipboard;
mod error;
mod files;
pub mod hotkeys;
pub mod i3;
pub mod notify;
pub mod overlay;
mod paint;
pub mod press;
pub mod sound;
pub mod stream;
mod text;
#[cfg(target_os = "linux")]
mod x11;

pub use error::DesktopError;
