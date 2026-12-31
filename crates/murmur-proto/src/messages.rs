//! What the Human does with messages that they wrote.

use serde::{Deserialize, Serialize};

use crate::EntryId;

/// `Request::Messages`. One message to a group has a copy for each agent, so these
/// name all that are meant.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "ask", rename_all = "snake_case")]
pub enum MessageAsk {
    /// Before the agent has it. Copies that arrived already stay.
    TakeBack { messages: Vec<EntryId> },
    /// Writes them again, with the same files, to the same agents. What still waits is
    /// taken back first. Fails if all of them arrived.
    Again {
        messages: Vec<EntryId>,
        /// Other words than before.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        text: Option<String>,
    },
}
