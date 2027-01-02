//! What is about machines and the Human, and not about a room.

use super::{LOGIN, Needs, OPEN, Rule, rule};
use crate::{ControlAsk, LocalAsk, LoginAsk, SshAsk, UpdateAsk};

impl SshAsk {
    pub(super) fn rule(&self) -> Rule {
        match self {
            Self::Look { .. } | Self::Result { .. } => OPEN.refused(),
            // It only takes something away.
            Self::Close { .. } | Self::Allow { allowed: false, .. } => OPEN.refused(),
            // The other machine wants to see the PIN as well.
            Self::Connect { .. } | Self::Allow { .. } | Self::Window { .. } => LOGIN.refused(),
            // Later steps have the ID that the page got for the login.
            Self::Terminal { act, .. } => rule(act.needs()).refused(),
        }
    }
}

impl ControlAsk {
    pub(super) fn rule(&self) -> Rule {
        match self {
            // As what machines tell about themselves. Only what the Human began can stay.
            Self::Look { .. } | Self::Keep { .. } => LOGIN.refused(),
            // The other machine wants to see the PIN as well.
            Self::Do { .. } | Self::Bring { .. } | Self::Allow { allowed: true, .. } => {
                LOGIN.refused().manages()
            }
            Self::Permit { allowed: true, .. } => LOGIN.refused().manages(),
            Self::Allow { allowed: false, .. } | Self::Permit { allowed: false, .. } => {
                OPEN.refused()
            }
            Self::Permits => LOGIN,
            // It opens nothing.
            Self::NotNow => OPEN,
            Self::Waiting => OPEN,
            // As the key itself. Its handler refuses agents and the page.
            Self::Press { .. } => OPEN.refused(),
            Self::TakeBack { .. } => LOGIN,
        }
    }
}

impl LocalAsk {
    pub(super) fn rule(&self) -> Rule {
        match self {
            Self::Look | Self::Check => OPEN,
            Self::Cursor { .. }
            | Self::Screen { .. }
            | Self::TryScreen
            | Self::Terminal { .. }
            | Self::InstallKeys { .. }
            | Self::RemoveKeys
            | Self::AtLogin { .. }
            | Self::TestKeys { .. }
            | Self::Repair
            | Self::Restart
            | Self::Rollback => LOGIN.manages(),
            // Its handler refuses everybody.
            Self::InStream { .. } => LOGIN.manages(),
        }
    }
}

impl LoginAsk {
    pub(super) fn rule(&self) -> Rule {
        match self {
            Self::Show | Self::Find | Self::Rooms => OPEN,
            // It only takes something away, and a program can begin it as well.
            Self::Stop | Self::Out { .. } => OPEN,
            Self::Nets | Self::NetPreview { .. } => OPEN,
            Self::Key | Self::IgnoreNet { .. } => LOGIN,
            Self::In { .. } | Self::Use { .. } => rule(Needs::Proof),
            Self::Join { .. } | Self::Enter { .. } | Self::Remove { .. } => {
                rule(Needs::Proof).manages()
            }
            // It counts after a day, and all machines tell of it.
            Self::Forgot { .. } => rule(Needs::Proof).manages(),
        }
    }
}

impl UpdateAsk {
    pub(super) fn rule(&self) -> Rule {
        match self {
            Self::Answer { .. } | Self::Look { .. } => LOGIN,
            Self::Check => OPEN,
        }
    }
}
