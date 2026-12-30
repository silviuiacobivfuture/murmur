//! Claude sessions of this machine that can be agents of a room.

use murmur_core::Label;
use serde::{Deserialize, Serialize};

/// One that is open in Claude Code, or an agent of another room here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FoundClaude {
    /// For `Request::EnableAgent`.
    pub claude_session: String,
    /// What Claude Code or murmur calls it. May be empty.
    pub title: String,
    pub folder: String,
    /// Whether Claude Code has it open now.
    pub is_open: bool,
    /// Where it is an agent already. It would leave that room.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<ElsewhereAgent>,
}

/// An agent in another room of this machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ElsewhereAgent {
    pub name: Label,
    pub room: Label,
    /// Whether it leads there. That room is then without a lead.
    pub leads: bool,
}
