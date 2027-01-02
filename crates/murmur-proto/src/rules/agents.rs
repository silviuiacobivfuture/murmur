//! What is needed to write to agents and to subagents, and for the app of the phone.

use super::{LOGIN, OPEN, Rule};
use crate::{AppAsk, DriveAsk, MessageAsk, SubagentAsk};

impl AppAsk {
    pub(super) fn rule(&self) -> Rule {
        match self {
            Self::Set { .. } => LOGIN,
        }
    }
}

impl SubagentAsk {
    pub(super) fn rule(&self) -> Rule {
        match self {
            // As a message of the Human to the agent.
            Self::Tell { .. } => LOGIN.waits(),
            Self::Take { .. } | Self::Stop { .. } => OPEN,
        }
    }
}

impl MessageAsk {
    pub(super) fn rule(&self) -> Rule {
        match self {
            // What the Human wrote is not for a program to stop.
            Self::TakeBack { .. } => LOGIN,
            // As any message of the Human.
            Self::Again { .. } => LOGIN.waits(),
        }
    }
}

impl DriveAsk {
    pub(super) fn rule(&self) -> Rule {
        match self {
            // What the Human does with an agent, as if they sat at it. The machine of the
            // agent wants to see who asks as well.
            Self::Look { .. } | Self::Set { .. } | Self::Run { .. } => LOGIN.refused(),
            Self::Room => OPEN,
            Self::SetRoom { .. } => LOGIN,
            // Each can speak only for the Claude that it names, and opens nothing.
            Self::Listen { .. } | Self::Tell { .. } | Self::Ran { .. } => OPEN,
        }
    }
}
