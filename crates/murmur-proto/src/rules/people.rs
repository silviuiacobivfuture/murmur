//! What is needed for what concerns other people.

use super::{LOGIN, OPEN, Rule, rule};
use crate::{AroundAsk, Needs, PeopleAsk, ShareAsk};

impl PeopleAsk {
    pub(super) fn rule(&self) -> Rule {
        match self {
            // Also reading: no agent may see what people write to each other.
            Self::Talk { .. }
            | Self::Write { .. }
            | Self::Seen { .. }
            | Self::Block { .. }
            | Self::Wishes
            | Self::AskAgent { .. }
            | Self::Refuse { .. } => LOGIN,
            // As in `ShareAsk`. The daemon refuses agents all the same.
            Self::End { .. } => OPEN,
            Self::Lend { .. }
            | Self::Around(AroundAsk::Yes { .. } | AroundAsk::AskAgent { .. }) => {
                rule(Needs::Password)
            }
            Self::Around(_) => LOGIN,
        }
    }
}

impl ShareAsk {
    pub(super) fn rule(&self) -> Rule {
        match self {
            // Reading, as in `Request::History`: also what others share with this Human.
            Self::Show | Self::Done { .. } => OPEN,
            Self::Give { .. } => rule(Needs::Password),
            // Like a no, which is always possible.
            Self::End { .. } => OPEN,
            Self::Guest { .. } => LOGIN.refused(),
        }
    }
}
