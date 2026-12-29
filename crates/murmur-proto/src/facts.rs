//! What machines tell about themselves.

use std::collections::BTreeMap;

use murmur_core::{Label, Resolved};
use serde::{Deserialize, Serialize};

use crate::{EntryId, Failure, Release, RoleFacts, TaskId, TurnEnd};

/// What a machine tells about itself. Fields may be added at any time.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Facts {
    /// The version of murmur that runs there.
    pub version: String,
    pub update: Option<Update>,
    /// Running subagents of each agent, oldest first.
    pub subagents: BTreeMap<Label, Vec<Subagent>>,
    /// Agents that were started with `murmur claude`, so murmur can restart
    /// them.
    pub restartable: Vec<Label>,
    /// The receive policy for agents without their own. `None` for a machine
    /// that never said, which means 0.1.6 or older.
    pub policy: Option<Resolved>,
    /// `None` for a machine with 0.2.1 or older, which can have no role.
    pub roles: Option<RoleFacts>,
    /// Answers that the Human read on that machine, at most `MAX_READ`.
    pub read: Vec<EntryId>,
    /// The newest version that this machine heard of.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub release: Option<Release>,
    /// How the last turn of agents ended, if there was more to say about it.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub turns: BTreeMap<Label, LastTurn>,
    /// Agents that somebody chose for tasks in Plane. Only the lead gives them out.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub chosen: Vec<ChosenAgent>,
}

/// How a turn ended, and when.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LastTurn {
    pub end: TurnEnd,
    /// In Unix milliseconds.
    pub at: u64,
}

/// Somebody set the label of an agent on a task in Plane.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChosenAgent {
    pub task: TaskId,
    pub agent: Label,
}

/// An update that was asked for from any machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Update {
    Running,
    /// The newest version is installed already.
    Current,
    Failed(Failure),
}

/// An agent that a Claude instance started for a part of its work.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Subagent {
    pub id: String,
    /// Such as "Explore".
    pub kind: String,
    /// In Unix milliseconds.
    pub since: u64,
}
