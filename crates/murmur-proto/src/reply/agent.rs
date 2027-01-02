//! What the lists show of an agent.

use murmur_core::{Label, Resolved};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentStatus {
    /// Waiting for messages.
    Idle,
    /// In the middle of a turn.
    Working,
    /// Its Claude instance stopped responding. Its inbox is kept.
    Offline,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentInfo {
    /// Used in addresses.
    pub name: Label,
    /// The Claude session's own name, for display. May be empty.
    pub title: String,
    pub status: AgentStatus,
    pub policy: Resolved,
    pub folder: String,
    /// What it is working on, or the outcome of its last turn.
    pub activity: String,
    /// When `status` last changed, in Unix milliseconds.
    pub since: u64,
    /// When it joined the room, in Unix milliseconds. 0 if its machine does not say.
    #[serde(default)]
    pub joined: u64,
    /// Its colour, as `give_hues` says. Only in a status.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hue: Option<u8>,
}
