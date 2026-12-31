//! What is asked about a text, and how its results are described.

use murmur_core::Address;
use murmur_proto::EntryId;

use super::Key;
use crate::action::Action;

/// What was asked about a text.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Telling {
    Read(Key),
    Proposals(String),
    Whole(Key, Address),
    /// With what is said about when it counts.
    Save(Key, String, String),
    Back(Key, String),
    Share(Key, Address, bool),
    Subagents(Key, bool),
    Help(Key, String),
    StopHelp,
    Yes(Key, EntryId),
    No(Key, EntryId, String),
    Propose(Key, String),
    /// Takes it back, or puts the answer away.
    Away(Key),
}

impl From<Telling> for Action {
    fn from(telling: Telling) -> Self {
        Self::Telling(Box::new(telling))
    }
}

impl Telling {
    pub(super) fn key(&self) -> Option<&Key> {
        match self {
            Self::Proposals(_) | Self::StopHelp => None,
            Self::Read(key)
            | Self::Whole(key, _)
            | Self::Save(key, ..)
            | Self::Back(key, _)
            | Self::Share(key, ..)
            | Self::Subagents(key, _)
            | Self::Help(key, _)
            | Self::Yes(key, _)
            | Self::No(key, ..)
            | Self::Propose(key, _)
            | Self::Away(key) => Some(key),
        }
    }

    pub fn failed(&self) -> String {
        match self {
            Self::Read(_) | Self::Proposals(_) | Self::Whole(..) | Self::StopHelp => {
                "The text was not read".into()
            }
            Self::Save(..) => "The text was not saved".into(),
            Self::Back(..) => "The older text did not come back".into(),
            Self::Share(_, who, _) => format!("Who can read the text of {who} did not change"),
            Self::Subagents(..) => "What subagents get did not change".into(),
            Self::Help(..) => "Claude did not write a text".into(),
            Self::Yes(..) | Self::No(..) => "Your answer did not count".into(),
            Self::Propose(..) => "Your proposal was not sent".into(),
            Self::Away(_) => "Your proposal is still there".into(),
        }
    }

    pub fn succeeded(&self) -> String {
        match self {
            Self::Read(_) | Self::Proposals(_) | Self::Whole(..) | Self::StopHelp => String::new(),
            Self::Save(_, _, when) => format!("Saved. {when}"),
            Self::Back(_, when) => format!("The older text counts again. {when}"),
            Self::Share(_, who, true) => format!("Others in the room can read the text of {who}"),
            Self::Share(_, who, false) => format!("Only you can read the text of {who} now"),
            Self::Subagents(_, true) => "Subagents get the texts too".into(),
            Self::Subagents(_, false) => "Subagents do not get the texts any more".into(),
            Self::Help(..) => "Claude proposed a text".into(),
            Self::Yes(..) => "The new text counts".into(),
            Self::No(_, _, who) => format!("You said no to {who}"),
            Self::Propose(_, who) => format!("Sent your proposal to {who}"),
            Self::Away(_) => "Put your proposal away".into(),
        }
    }
}
