//! The log of murmur itself: what it did, and what went wrong.

use murmur_core::Label;
use serde::{Deserialize, Serialize};

use crate::{Failure, Needs, Rule, rules::rule};

/// What the switch for agents says. The page has the same.
pub const LOG_AGENTS: &str = "Your agents can then tell you why something in murmur did not \
    work. They see names of files, agents and machines, and never the text of messages, what you \
    copied, or a password. Each reading is in the log. It counts on all your machines, and \
    agents of other people can never read it.";

/// The most records of one machine in one answer.
pub const MAX_LOG: usize = 1000;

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
    /// In the text, the code or what it is about, in any case.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub text: String,
    /// At most the newest this many of each machine, and never more than `MAX_LOG`.
    pub limit: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "ask", rename_all = "snake_case")]
pub enum LogAsk {
    /// Needs the password each time, since it says much about the Human.
    Read {
        /// All machines of the Human if empty.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        machines: Vec<Label>,
        wanted: LogWanted,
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
    /// By the part of murmur that notifies: nothing could show this notice.
    NotShown { failure: Failure },
}

impl LogAsk {
    pub(crate) fn rule(&self) -> Rule {
        match self {
            Self::Read { .. } => rule(Needs::Password),
            // Its handler wants an agent of this machine.
            Self::ByAgent { .. } | Self::NotShown { .. } => rule(Needs::Nothing),
            // No secret, and the page shows it too. `murmur status` has the same machines.
            Self::Reaches { .. } | Self::Why { .. } => rule(Needs::Nothing),
            Self::SetAgents { .. } => rule(Needs::Login),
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
