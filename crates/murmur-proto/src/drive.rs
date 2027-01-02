//! What the Human sets on a running agent and runs in it, as if they sat at its terminal:
//! the model, the effort, and the commands that begin with a slash.
//!
//! Nothing here goes through a terminal. murmur's plugin carries it out inside the Claude
//! itself, so it can never reach a shell below a Claude that ended. Only the Human may ask
//! for it: text from an agent stays text, also if it begins with a slash.

mod known;
mod state;
mod table;
mod told;
mod typed;

use murmur_core::Address;
use serde::{Deserialize, Serialize};

pub use self::{
    known::main_name,
    state::{AgentState, CommandRun, DriveWay, RunState, Tunes},
    table::{AgentCommand, CommandSource, Usable, usable},
    told::Told,
    typed::{Typed, typed},
};
use crate::{
    ClaudeChange, ClaudeParts, ClaudeScope, McpDraft, MemoryFile, Secret, facts, room::is_false,
};

/// Models by the short names of Claude Code, for lists. Any other name can be typed.
pub const MODELS: [(&str, &str); 4] = [
    ("fable", "Fable"),
    ("opus", "Opus"),
    ("sonnet", "Sonnet"),
    ("haiku", "Haiku"),
];
/// The longest text that a command gives back here. The terminal has all of it.
pub const MAX_RUN_TEXT: usize = 16 * 1024;
/// The longest that can stand behind a command.
pub const MAX_RUN_WORDS: usize = 16 * 1024;
/// Commands of one agent that murmur remembers.
pub const KEPT_RUNS: usize = 30;
/// More than any Claude has.
pub const MAX_COMMANDS: usize = 1_000;

/// What to tell before the model changes while an agent runs.
pub const MODEL_NOTE: &str = "A new model reads the whole conversation again once. That costs \
     more than a usual step.";
/// Why the terminal can show something else.
pub const FOOTER_NOTE: &str = "The terminal of the agent can go on showing the old model.";
/// What there is to say about the router in place of its commands.
pub const ROUTER_NOTE: &str = "The router of this machine uses the model from its next step. If its Claude Code is older \
     than 2.1.287, the model counts from the next start. The router has no / commands.";

/// How hard a model thinks, in the words of Claude Code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Effort {
    Low,
    Medium,
    High,
    Xhigh,
    Max,
}

impl Effort {
    pub const ALL: [Self; 5] = [Self::Low, Self::Medium, Self::High, Self::Xhigh, Self::Max];

    pub fn word(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::Xhigh => "xhigh",
            Self::Max => "max",
        }
    }

    pub fn from_word(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|one| one.word() == word)
    }
}

/// A model and an effort. `None` leaves it to Claude Code.
#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(default)]
pub struct Tune {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(
        skip_serializing_if = "Option::is_none",
        deserialize_with = "facts::readable"
    )]
    pub effort: Option<Effort>,
}

impl Tune {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// This one, and for what it leaves open the other one.
    #[must_use]
    pub fn or(&self, other: &Self) -> Self {
        Self {
            model: self.model.clone().or_else(|| other.model.clone()),
            effort: self.effort.or(other.effort),
        }
    }

    /// Such as "opus, high".
    pub fn words(&self) -> String {
        let effort = self.effort.map(|effort| effort.word().to_owned());
        let parts: Vec<_> = self.model.clone().into_iter().chain(effort).collect();
        parts.join(", ")
    }
}

/// Whose model and effort.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TuneOf {
    #[default]
    Agent,
    /// Every subagent of it that has no choice of its own, now and later.
    Subagents,
    /// One that runs, by its ID.
    Subagent(String),
}

/// What the Human wants to run in an agent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunAsk {
    /// Without the slash.
    pub command: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub words: String,
    /// `AgentState::conversation`, as the Human saw it. If the agent is in another one by
    /// now, nothing runs.
    pub conversation: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetAsk {
    #[serde(default, skip_serializing_if = "is_agent")]
    pub of: TuneOf,
    /// All of it from now on, so an empty one goes back to what Claude Code has.
    pub tune: Tune,
    /// The Human knows that this starts the agent again, see `DriveReply::Restarts`.
    #[serde(default, skip_serializing_if = "is_false")]
    pub sure: bool,
}

fn is_agent(of: &TuneOf) -> bool {
    *of == TuneOf::Agent
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "ask", rename_all = "snake_case")]
pub enum DriveAsk {
    /// `DriveReply::State`.
    Look {
        agent: Address,
    },
    /// `DriveReply::Set` or `DriveReply::Restarts`.
    Set {
        agent: Address,
        #[serde(flatten)]
        set: SetAsk,
    },
    /// `DriveReply::Began`. What comes of it is in `AgentState::runs`.
    Run {
        agent: Address,
        #[serde(flatten)]
        run: RunAsk,
    },
    /// `DriveReply::Parts`: its MCP servers, plugins and so on.
    Parts {
        agent: Address,
    },
    /// `DriveReply::Memory`.
    Memory {
        agent: Address,
        file: MemoryFile,
    },
    /// What the Human pasted, as a form. It changes nothing. `DriveReply::Server`.
    ReadServer {
        text: Secret,
    },
    /// `DriveReply::Asks` without `sure`. Then `DriveReply::Changed`, or
    /// `DriveReply::Began` if the Claude itself does it.
    Change {
        agent: Address,
        change: Box<ClaudeChange>,
        #[serde(default, skip_serializing_if = "is_false")]
        sure: bool,
        /// Of murmur, see `ClaudeChange::needs_password`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        password: Option<Secret>,
    },
    /// A new conversation for the same agent. `DriveReply::Asks` without `sure`, then
    /// `DriveReply::Began`.
    Fresh {
        agent: Address,
        #[serde(flatten)]
        fresh: FreshAsk,
    },
    /// With which model and effort new agents of the room start. `DriveReply::Room`.
    Room,
    SetRoom {
        tune: Tune,
    },
    /// By murmur's plugin in a Claude: what it can do. The connection stays open, and
    /// each `DriveReply::Order` on it is to be carried out.
    Listen {
        claude_session: String,
        #[serde(flatten)]
        told: Told,
    },
    /// By the same: what changed since.
    Tell {
        claude_session: String,
        #[serde(flatten)]
        told: Told,
    },
    /// By the same: the new conversation that an order wanted is there.
    Freshed {
        claude_session: String,
        id: String,
        /// The Claude session of now, or nothing if it did not work.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        to: Option<String>,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        why: String,
    },
    /// By the same: how far a command is.
    Ran {
        claude_session: String,
        id: String,
        #[serde(flatten)]
        how: RunEnd,
    },
}

impl DriveAsk {
    /// The Claude instance that asks, if one does.
    pub fn claude_session(&self) -> Option<&str> {
        match self {
            Self::Listen { claude_session, .. }
            | Self::Tell { claude_session, .. }
            | Self::Freshed { claude_session, .. }
            | Self::Ran { claude_session, .. } => Some(claude_session),
            Self::Look { .. }
            | Self::Set { .. }
            | Self::Run { .. }
            | Self::Parts { .. }
            | Self::Memory { .. }
            | Self::ReadServer { .. }
            | Self::Change { .. }
            | Self::Fresh { .. }
            | Self::Room
            | Self::SetRoom { .. } => None,
        }
    }

    /// The agent that the Human means.
    pub fn agent(&self) -> Option<&Address> {
        match self {
            Self::Look { agent }
            | Self::Set { agent, .. }
            | Self::Run { agent, .. }
            | Self::Parts { agent }
            | Self::Memory { agent, .. }
            | Self::Change { agent, .. }
            | Self::Fresh { agent, .. } => Some(agent),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FreshAsk {
    /// As in `RunAsk`.
    pub conversation: String,
    /// What the agent reads first in the new one. It can be empty.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub words: String,
    #[serde(default, skip_serializing_if = "is_false")]
    pub sure: bool,
}

/// A command as Claude Code lists it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FoundCommand {
    pub name: String,
    pub description: String,
    pub source: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "how", rename_all = "snake_case")]
pub enum RunEnd {
    /// The agent works on it. Its answer comes as `Done`.
    Works,
    Done {
        #[serde(default)]
        text: String,
    },
    /// The conversation is another one now, so nothing ran.
    Moved,
    /// Claude Code did not run it.
    Failed {
        #[serde(default)]
        why: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "drive", rename_all = "snake_case")]
pub enum DriveReply {
    State(Box<AgentState>),
    /// It counts from the next step of the agent.
    Set,
    /// Nothing happened yet. The same with `sure` does it.
    Restarts {
        lines: Vec<String>,
    },
    Began {
        id: String,
    },
    Parts(Box<ClaudeParts>),
    Memory {
        /// Empty if there is no such file.
        text: String,
        /// Of this text. Nothing if there is no such file.
        #[serde(default)]
        mark: Option<String>,
        path: String,
    },
    Server {
        name: String,
        #[serde(default)]
        scope: Option<ClaudeScope>,
        server: Box<McpDraft>,
    },
    /// Nothing happened yet. The same with `sure` does it.
    Asks {
        lines: Vec<String>,
        /// With the password of murmur.
        password: bool,
    },
    Changed {
        /// In a sentence.
        text: String,
        /// It counts only once the agent starts again.
        restart: bool,
    },
    Room {
        tune: Tune,
    },
    Order(DriveOrder),
    /// To murmur's plugin: this Claude is no agent of murmur.
    Nobody,
}

/// To the plugin in a Claude. One line of JSON each.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "order", rename_all = "snake_case")]
pub enum DriveOrder {
    Run {
        id: String,
        command: String,
        words: String,
    },
    /// Begin a new conversation, and say which one with `DriveAsk::Freshed`.
    Fresh { id: String, words: String },
    /// All that was chosen, from the next step on.
    Tune(Tunes),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_effort_of_a_later_version_is_none_here() {
        let tune: Tune =
            serde_json::from_str(r#"{"model":"opus","effort":"beyond"}"#).unwrap_or_default();
        assert_eq!(tune.model.as_deref(), Some("opus"));
        assert_eq!(tune.effort, None);
    }
}
