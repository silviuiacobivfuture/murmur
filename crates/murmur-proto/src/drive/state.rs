//! What screens see of an agent: what it uses, its commands and what came of them.

use std::collections::BTreeMap;

use murmur_core::Label;
use serde::{Deserialize, Serialize};

use super::{AgentCommand, Tune};
use crate::{AgentAbout, AgentSpent, Failure, room::is_false};

/// All that the Human chose for one agent.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tunes {
    pub agent: Tune,
    pub subagents: Tune,
    /// By ID.
    pub each: BTreeMap<String, Tune>,
}

/// How a change of the model or the effort gets to the agent.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DriveWay {
    /// From its next step on.
    Live,
    /// It starts again and keeps its conversation.
    Restart,
    /// Only in its own terminal.
    #[default]
    Terminal,
}

/// All about one agent that the Human can set or run.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AgentState {
    /// A mark of the conversation it is in. It says nothing else.
    pub conversation: String,
    pub way: DriveWay,
    /// What it uses, as far as murmur knows.
    pub now: Tune,
    /// What the Human chose in murmur.
    pub chosen: Tunes,
    /// What its running subagents use, by ID.
    pub subagents: BTreeMap<String, Tune>,
    /// Why no command can run now. The list is then empty, or from before.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<Failure>,
    pub commands: Vec<AgentCommand>,
    /// How full its context is, and what it used.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub used: Option<Box<AgentSpent>>,
    /// Not for guests.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub about: Option<Box<AgentAbout>>,
    /// Oldest first, at most `KEPT_RUNS`.
    pub runs: Vec<CommandRun>,
}

/// A command that the Human ran.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandRun {
    pub id: String,
    pub command: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub words: String,
    /// In Unix milliseconds.
    pub at: u64,
    /// The person who ran it, if it was not the Human of that machine.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<Label>,
    pub state: RunState,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunState {
    /// The agent gets to it once its turn is over.
    Waits,
    /// The agent works on it.
    Works,
    Done {
        /// Empty if it had nothing to say.
        text: String,
        /// Only the beginning is here.
        #[serde(default, skip_serializing_if = "is_false")]
        is_cut: bool,
        at: u64,
    },
    Failed {
        failure: Failure,
        at: u64,
    },
}

impl RunState {
    pub fn is_open(&self) -> bool {
        matches!(self, Self::Waits | Self::Works)
    }
}
