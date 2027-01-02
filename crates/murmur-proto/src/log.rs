//! The log of murmur itself: what it did, and what went wrong.

use murmur_core::Label;
use serde::{Deserialize, Serialize};

/// The later ones are worse.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LogLevel {
    Detail,
    Info,
    Warning,
    Error,
}

/// The part of murmur that it is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LogPart {
    Murmur,
    Connections,
    Nets,
    Files,
    Clipboard,
    Messages,
    Agents,
    Tasks,
    Rooms,
    Login,
    Screens,
    Notices,
    Update,
    Machine,
    /// Of a newer murmur.
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogRecord {
    /// Grows with each record of a machine. The log gives it.
    #[serde(default)]
    pub number: u64,
    /// Unix milliseconds, by the clock of that machine.
    pub at: u64,
    pub level: LogLevel,
    pub part: LogPart,
    /// Of an error, for `murmur explain`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub code: String,
    pub text: String,
    /// What the same thing has in all its records, such as the hash of a file, also on the
    /// other machine.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub about: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub room: Option<String>,
    /// The other machine.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub peer: Option<Label>,
    /// How often it happened in a row.
    #[serde(default = "once", skip_serializing_if = "is_once")]
    pub times: u32,
}

impl LogRecord {
    #[must_use]
    pub fn about(self, about: &str) -> Self {
        Self {
            about: about.into(),
            ..self
        }
    }
}

fn once() -> u32 {
    1
}

fn is_once(times: &u32) -> bool {
    *times == 1
}
