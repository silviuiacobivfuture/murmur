//! How far a message has come.

use serde::{Deserialize, Serialize};

/// Where a message is on its way to the agent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Delivery {
    /// Waiting on the sender for the other machine.
    Queued,
    /// On the other machine, held for the agent's next turn.
    Received,
    /// Cleared to wake the agent now.
    Ready,
    AwaitingApproval,
    Delivered,
    Rejected,
    Expired,
}

impl Delivery {
    pub fn is_final(self) -> bool {
        matches!(self, Self::Delivered | Self::Rejected | Self::Expired)
    }
}
