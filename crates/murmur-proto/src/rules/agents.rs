//! What is needed to write to agents, to subagents and to the router, and for the app of the phone.

use super::{LOGIN, OPEN, Rule};
use crate::{AppAsk, DriveAsk, MessageAsk, RouteAsk, SubagentAsk};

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
            Self::Look { .. }
            | Self::Set { .. }
            | Self::Run { .. }
            | Self::Parts { .. }
            | Self::Memory { .. }
            | Self::Fresh { .. } => LOGIN.refused(),
            // Its handler wants the password too, where something new could run.
            Self::Change { .. } => LOGIN.refused(),
            // It only reads what the Human pasted.
            Self::ReadServer { .. } | Self::Room => OPEN,
            Self::SetRoom { .. } => LOGIN,
            // Each can speak only for the Claude that it names, and opens nothing.
            Self::Listen { .. } | Self::Tell { .. } | Self::Ran { .. } | Self::Freshed { .. } => {
                OPEN
            }
        }
    }
}

impl RouteAsk {
    pub(super) fn rule(&self) -> Rule {
        match self {
            // Sending is a request of its own, with the PIN of that room.
            Self::Find { .. } | Self::Show => OPEN,
            // Their handlers let only the router or the Human do it.
            Self::Chat { .. } | Self::Places { .. } | Self::HandOn { .. } => OPEN,
            Self::Set { .. } | Self::Tune { .. } | Self::Turn { .. } => LOGIN,
            // In the name of the Human, as `Request::Send`.
            Self::Say { .. } | Self::Elsewhere { .. } => LOGIN.waits(),
        }
    }
}
