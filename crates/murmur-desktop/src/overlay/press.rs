//! What the Human can press on a card.

use serde::{Deserialize, Serialize};

use crate::notify::Subject;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Press {
    /// Allow or Deny, and the like.
    Decide {
        subject: Subject,
        allow: bool,
    },
    /// Opens murmur.
    Open,
    /// Takes one box away.
    Close {
        id: u64,
    },
    /// Stops all files that move now, and what waits behind them.
    StopAll,
    Stop(FileId),
    /// Fetches the rest.
    Again(FileId),
    /// Takes the card with the files away.
    Seen,
}

/// A transfer. Each room counts its own.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub(crate) struct FileId {
    pub room: String,
    pub id: u64,
}
