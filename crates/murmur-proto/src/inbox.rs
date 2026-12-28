//! What waits for the Human in all rooms of a machine.

use murmur_core::{Address, Label};
use serde::{Deserialize, Serialize};

use crate::{Item, RoleRequest};

pub const INBOX_ITEMS: usize = 200;
/// The answers a machine remembers as read. The newest ones stay.
pub const MAX_READ: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InboxItem {
    /// The ID that `Request::Select` takes. An answer goes to this room,
    /// whichever one a screen shows.
    #[serde(rename = "session")]
    pub room: String,
    #[serde(rename = "session_name")]
    pub room_name: Label,
    pub what: Waiting,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
// These are sent at once and never stored in bulk, so their size is no concern.
#[allow(clippy::large_enum_variant)]
pub enum Waiting {
    /// A message between agents that needs an answer.
    Approval {
        item: Item,
    },
    Question {
        item: Item,
    },
    Dialog {
        item: Item,
    },
    Role {
        request: RoleRequest,
    },
    /// The lead is away.
    Leaderless {
        agent: Address,
        since: u64,
    },
    /// The newest answer of an agent, if the Human has not read it yet. Reading
    /// it covers the earlier ones. Of a long text only the beginning is here,
    /// which then ends with "…".
    Answer {
        item: Item,
    },
}
