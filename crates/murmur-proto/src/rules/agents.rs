//! What is needed to write to agents and to subagents, and for the app of the phone.

use super::{OPEN, PIN, Rule};
use crate::{AppAsk, MessageAsk, SubagentAsk};

impl AppAsk {
    pub(super) fn rule(&self) -> Rule {
        match self {
            Self::Set { .. } => PIN,
        }
    }
}

impl SubagentAsk {
    pub(super) fn rule(&self) -> Rule {
        match self {
            // As a message of the Human to the agent.
            Self::Tell { .. } => PIN.waits(),
            Self::Take { .. } | Self::Stop { .. } => OPEN,
        }
    }
}

impl MessageAsk {
    pub(super) fn rule(&self) -> Rule {
        match self {
            // What the Human wrote is not for a program to stop.
            Self::TakeBack { .. } => PIN,
            // As any message of the Human.
            Self::Again { .. } => PIN.waits(),
        }
    }
}
