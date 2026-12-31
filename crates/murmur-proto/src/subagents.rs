//! The agents that a Claude instance starts for parts of its own work, and what
//! the Human writes to one of them.

use murmur_core::Address;
use serde::{Deserialize, Serialize};

/// The longest text for a subagent, in bytes, with `SUBAGENT_LINE` for each line. It
/// gets it whole from one hook, whose output has a limit.
pub const MAX_SUBAGENT_TEXT: usize = 7_000;
pub const SUBAGENT_LINE: usize = 2;

/// One that runs. Everything but the first three is empty if it is not known.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Subagent {
    pub id: String,
    /// Such as "Explore".
    pub kind: String,
    /// In Unix milliseconds.
    pub since: u64,
    /// What its agent called its task, in a few words.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub task: String,
    /// The tool that it used last, such as "Read: main.rs".
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub doing: String,
}

/// One that ended a short time ago.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EndedSubagent {
    pub id: String,
    pub kind: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub task: String,
    /// When it began and ended, in Unix milliseconds.
    pub since: u64,
    pub at: u64,
    pub how: SubagentEnd,
    /// The beginning of what it said last. Empty if it may hold a secret.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub said: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SubagentEnd {
    /// It gave its result to its agent.
    Done,
    /// An error stopped it.
    Failed,
    /// Its Claude ended, or was closed.
    WithClaude,
}

/// Which subagent a message was for, as it was known then. In entries as JSON.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct NamedSubagent {
    pub id: String,
    pub kind: String,
    pub task: String,
}

impl NamedSubagent {
    /// Such as `Explore "Find the login code"`, or its ID if nothing else is known.
    pub fn title(&self) -> String {
        match (self.kind.as_str(), self.task.as_str()) {
            ("", "") => self.id.clone(),
            (kind, "") => kind.into(),
            ("", task) => format!("\"{task}\""),
            (kind, task) => format!("{kind} \"{task}\""),
        }
    }
}

/// `Request::Subagents`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "ask", rename_all = "snake_case")]
pub enum SubagentAsk {
    /// The Human writes to one subagent of an agent of theirs.
    Tell {
        agent: Address,
        /// Its whole ID.
        subagent: String,
        text: String,
        /// Sends it to the agent, which is asked to pass it on. That also reaches
        /// a subagent that ended.
        #[serde(default)]
        through: bool,
    },
    /// By a hook in a subagent that used a tool: takes what waits for it.
    Take {
        claude_session: String,
        id: String,
        kind: String,
    },
    /// By a hook in a subagent that wants to end. If something waits for it, it
    /// goes on with that, and has not ended.
    Stop {
        claude_session: String,
        id: String,
        kind: String,
        /// What it said last.
        said: String,
        /// It is certain to end: a hook held it back before, or an error stops it.
        ends: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        failed: bool,
    },
}

impl SubagentAsk {
    /// The Claude instance whose hook asks.
    pub fn claude_session(&self) -> Option<&str> {
        match self {
            Self::Tell { .. } => None,
            Self::Take { claude_session, .. } | Self::Stop { claude_session, .. } => {
                Some(claude_session)
            }
        }
    }
}
