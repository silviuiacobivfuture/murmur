//! The log of murmur itself: what it did, and what went wrong.

use murmur_core::Label;
use serde::{Deserialize, Serialize};

use crate::{Failure, Needs, Rule, Secret, room::is_false, rules::rule};

/// What the switch for agents says. The page has the same.
pub const LOG_AGENTS: &str = "Your agents can then tell you why something in murmur did not \
    work. They see names of files, agents and machines, and never the text of messages, what you \
    copied, or a password. Each reading is in the log. It counts on all your machines, and \
    agents of other people can never read it.";

/// The most records of one machine in one answer.
pub const MAX_LOG: usize = 1000;
/// A screen that was opened with the password shows the log for so long after it was used.
pub const LOG_OPEN_SECONDS: u64 = 15 * 60;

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
    /// Why it happened, if that is known. Records of older versions have it in `text`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub why: String,
    /// What the Human can do.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub fix: String,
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

    /// What happened and why, in one line.
    pub fn says(&self) -> String {
        match self.why.is_empty() {
            true => self.text.clone(),
            false => format!("{}: {}", self.text, self.why),
        }
    }
}

fn once() -> u32 {
    1
}

fn is_once(times: &u32) -> bool {
    *times == 1
}

fn is_zero(time: &u64) -> bool {
    *time == 0
}

/// Which records somebody wants to see. What is empty leaves nothing out.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LogWanted {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<LogPart>,
    /// This level and worse ones.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub level: Option<LogLevel>,
    /// Unix milliseconds.
    pub since: u64,
    /// Not after this time. 0 if it does not matter.
    #[serde(skip_serializing_if = "is_zero")]
    pub until: u64,
    /// In the text, the code or what it is about, in any case.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub text: String,
    /// At most the newest this many of each machine, and never more than `MAX_LOG`.
    pub limit: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "ask", rename_all = "snake_case")]
// These are sent at once and never stored in bulk, so their size is no concern.
#[allow(clippy::large_enum_variant)]
pub enum LogAsk {
    /// Opens the log on this connection, for `LOG_OPEN_SECONDS` after it was last used.
    Open { password: Secret },
    /// The screen of the log was left.
    Close,
    /// Needs the password each time, since it says much about the Human. Not where it was
    /// opened.
    Read {
        /// All machines of the Human if empty.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        machines: Vec<Label>,
        wanted: LogWanted,
        /// The screen asks by itself. That does not keep the log open.
        #[serde(default, skip_serializing_if = "is_false")]
        follow: bool,
    },
    /// The same for an agent here, which is a Claude of the Human. Refused if they turned
    /// that off. Each one is written into the log.
    ByAgent {
        claude_session: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        machines: Vec<Label>,
        wanted: LogWanted,
    },
    /// Whether agents may read the log, on all machines of the Human.
    SetAgents { allowed: bool },
    /// Who reaches whom. Answered by `Reply::Reaches`. For an agent as `ByAgent`.
    Reaches {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        claude_session: Option<String>,
    },
    /// Why a machine is gone. Answered by `Reply::WhyGone`.
    Why { machine: Label },
    /// How all machines were in the last hour or day, for a screen. Answered by
    /// `Reply::LogLook`.
    Look { day: bool },
    /// By the part of murmur that notifies: nothing could show this notice.
    NotShown { failure: Failure },
    /// By the same part: notices can be shown again.
    CanShow,
    /// By `murmur copy` and `murmur paste`: what they found on the clipboard of the system.
    Clipboard(ClipboardUse),
}

/// One use of the clipboard of the system. It never has what was copied.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClipboardUse {
    /// `copy`, `add` or `paste`.
    pub act: String,
    /// What it was, such as "2 files". Empty if nothing could be read.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub found: String,
    /// How it was read, such as Wayland.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub through: String,
    /// What murmur pressed and where, or why it pressed nothing.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub keys: String,
    /// The names of the formats that the other program offered.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub offered: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure: Option<Failure>,
    /// How the Human was told, such as "in a notification". Empty without a hotkey.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub told: String,
    /// Why no notification was shown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub untold: Option<Failure>,
}

impl ClipboardUse {
    pub fn of(act: &str) -> Self {
        Self {
            act: act.into(),
            found: String::new(),
            through: String::new(),
            keys: String::new(),
            offered: Vec::new(),
            failure: None,
            told: String::new(),
            untold: None,
        }
    }
}

impl LogAsk {
    pub(crate) fn rule(&self) -> Rule {
        match self {
            Self::Read { .. } => rule(Needs::Password),
            Self::Open { .. } => rule(Needs::Proof),
            Self::Close => rule(Needs::Nothing),
            // Its handler wants an agent of this machine.
            Self::ByAgent { .. } | Self::NotShown { .. } | Self::CanShow | Self::Clipboard(_) => {
                rule(Needs::Nothing)
            }
            // No secret, and the page shows it too. `murmur status` has the same machines.
            Self::Reaches { .. } | Self::Why { .. } => rule(Needs::Nothing),
            // The same rule as for the page of a machine.
            Self::SetAgents { .. } | Self::Look { .. } => rule(Needs::Login),
        }
    }
}

/// What one machine has.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MachineLog {
    pub machine: Label,
    /// Oldest first.
    pub records: Vec<LogRecord>,
    /// How many milliseconds its clock is ahead of the one here.
    #[serde(default)]
    pub ahead: i64,
    /// Why there are none, or only those that this machine kept of it: warnings, errors,
    /// starts and stops.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<Failure>,
}
