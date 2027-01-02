//! The ways to reach the Human, and what each must be able to do.

use std::{fmt, str::FromStr, sync::Arc};

use murmur_core::{Diagnostic, Label, Popups};
use murmur_proto::{EntryId, Moving, Transfer};
use serde::{Deserialize, Serialize};

use super::Notice;
use crate::DesktopError;

/// What the cursor badge is used for.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CursorMode {
    Off,
    Files,
    Clips,
    #[default]
    All,
}

impl CursorMode {
    pub(super) fn covers(self, what: Moving) -> bool {
        match self {
            Self::Off => false,
            Self::Files => what == Moving::File,
            Self::Clips => what == Moving::Clip,
            Self::All => true,
        }
    }
}

impl FromStr for CursorMode {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, String> {
        match value {
            "off" => Ok(Self::Off),
            "files" => Ok(Self::Files),
            "clips" => Ok(Self::Clips),
            "all" => Ok(Self::All),
            _ => Err("use off, files, clips or all".into()),
        }
    }
}

/// Ways to reach the Human, best first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Channel {
    CursorBadge,
    /// murmur's own box, or the card with the files.
    Card,
    SystemNotification,
    StatusBar,
    NextCommand,
}

impl fmt::Display for Channel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::CursorBadge => "cursor badge",
            Self::Card => "murmur's own box",
            Self::SystemNotification => "system notification",
            Self::StatusBar => "status bar",
            Self::NextCommand => "next command",
        })
    }
}

/// What the Human is asked to decide about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Subject {
    /// Whether a message may be delivered.
    Message(EntryId),
    /// Whether the interrupted paste should continue.
    Paste,
    /// What to do with pasted files where the program in front takes only text.
    Files,
    /// What Claude Code asks. It cannot be answered in a notification.
    Dialog(EntryId),
}

impl Subject {
    /// The buttons for yes and no, if that can answer it.
    pub(super) fn labels(self) -> Option<(&'static str, &'static str)> {
        match self {
            Self::Message(_) => Some(("Allow", "Deny")),
            Self::Paste => Some(("Continue", "Give up")),
            Self::Files => Some(("Save it", "Save and show")),
            Self::Dialog(_) => None,
        }
    }
}

/// The Human's answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Decision {
    pub subject: Subject,
    pub allow: bool,
}

pub(super) type Decide = Arc<dyn Fn(Decision) + Send + Sync>;
/// Called from another thread, so it must not block for long.
pub type OpenWindow = Arc<dyn Fn() + Send + Sync>;

/// One line of `murmur doctor`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ChannelReport {
    pub channel: Channel,
    pub works: bool,
    /// The one ordinary events go to now.
    pub active: bool,
    /// Why it does not work and what to do, or empty.
    pub why: String,
    pub fix: String,
}

pub(super) trait BadgeChannel: Send {
    fn moved(&mut self, transfer: &Transfer) -> Result<(), Missed>;
    fn approval(&mut self, machine: &Label) -> Result<(), Missed>;
    fn hide(&mut self);
    fn check(&mut self) -> Result<(), Missed>;
}

pub(super) trait SystemChannel: Send {
    fn send(&mut self, notice: &Notice, popups: Popups) -> Result<(), DesktopError>;
    /// Says how far the files are, in one notification that changes. `None` takes it away.
    /// Only for desktops that have no place for a card.
    fn progress(&mut self, _words: Option<(&str, &str)>) {}
    /// Withdraws a question, where the platform allows it.
    fn close(&mut self, subject: Subject);
    fn check(&mut self) -> Result<(), DesktopError>;
    fn is_paused(&mut self) -> bool;
}

/// Why a channel cannot be used now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Missed {
    pub why: String,
    pub fix: String,
}

impl Missed {
    pub fn new(why: &str, fix: &str) -> Self {
        Self {
            why: why.into(),
            fix: fix.into(),
        }
    }
}

impl From<&DesktopError> for Missed {
    fn from(error: &DesktopError) -> Self {
        Self {
            why: error.why(),
            fix: error.fix(),
        }
    }
}

/// For systems and displays without a badge.
pub(super) struct NoBadge;

impl NoBadge {
    fn missed() -> Missed {
        Missed::new(
            "the badge needs Linux with X11",
            "nothing to do; murmur uses the next channel",
        )
    }
}

impl BadgeChannel for NoBadge {
    fn moved(&mut self, _transfer: &Transfer) -> Result<(), Missed> {
        Err(Self::missed())
    }

    fn approval(&mut self, _machine: &Label) -> Result<(), Missed> {
        Err(Self::missed())
    }

    fn hide(&mut self) {}

    fn check(&mut self) -> Result<(), Missed> {
        Err(Self::missed())
    }
}
