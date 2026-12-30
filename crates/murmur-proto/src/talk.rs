//! Conversations that the Human removed from their lists.

use murmur_core::{Label, Recipient, Timestamp};
use serde::{Deserialize, Serialize};

use crate::AgentRef;

/// Whom a conversation of the Human is with.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Talk {
    Agent(AgentRef),
    /// Everybody, or those of a project. The name in entries is that of 0.4.
    #[serde(rename = "team")]
    Group(Label),
}

/// A conversation that lists leave out, until there is a message in it that is
/// newer than `at`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemovedTalk {
    pub with: Recipient,
    pub at: Timestamp,
}
