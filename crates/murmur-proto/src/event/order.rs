//! What one machine wants another one to do.

use murmur_core::Label;
use serde::{Deserialize, Serialize};

use super::EntryId;

/// See `Event::Order`. It can only lead to things that are safe to repeat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Order {
    /// Install the newest signed release.
    Update,
    /// Start an agent's Claude again, in the same conversation.
    Restart(Label),
    /// Start a Claude that takes over as lead. It carries no command and
    /// no text, and the machine must allow it.
    Start {
        /// One where an agent of this room worked before. `None` is murmur's
        /// own empty folder.
        folder: Option<String>,
        /// The choice of lead that it replaces. If there is a later one,
        /// nothing is started.
        replaces: Option<EntryId>,
    },
}
