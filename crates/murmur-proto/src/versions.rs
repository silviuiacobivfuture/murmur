//! Machines with different versions of murmur do no work together. This file
//! says what still passes between them. The newer side sees to it, since the
//! older one may not know the rule.
//!
//! The log has no gaps, so it always passes as a whole. Work for a machine of
//! another version is written as `Event::Later`, which that one keeps without
//! effect until it was updated. Work that comes from one is kept, and counts once
//! that machine was updated. `rules.rs` says the same about requests.

use murmur_core::Label;
use serde::{Deserialize, Serialize};

use crate::{DialogReply, Event, Order, PeerAsk, PeerMessage, Update};

/// What happens to something between two machines with different versions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Passage {
    /// It is needed to mend this, or for security, or is only knowledge about
    /// the room.
    Passes,
    /// It is kept, and counts once both have the same version.
    Waits,
    /// Whoever asks is told so at once, with `versions.differ`.
    Refused,
}

/// Whether two versions may work together. Any difference counts.
pub fn is_same_version(one: &str, other: &str) -> bool {
    !one.is_empty() && one == other
}

impl Event {
    /// For an entry that is for a machine of another version, or by one.
    pub fn passage(&self) -> Passage {
        match self {
            Self::MachineJoined { .. }
            | Self::MachineRemoved { .. }
            | Self::MachineRenamed { .. }
            | Self::MachineOf { .. }
            | Self::HumanNamed { .. }
            | Self::Phone { .. }
            | Self::PhonePass { .. }
            | Self::NetNamed { .. }
            | Self::NetAllowed { .. }
            | Self::RoomMoved { .. }
            | Self::RoomRenamed { .. }
            | Self::AgentRenamed { .. }
            | Self::AgentDismissed { .. }
            | Self::TeamChanged { .. }
            | Self::TeamSet { .. }
            | Self::Template { .. }
            | Self::ConversationRemoved { .. }
            | Self::UpdateAnswered { .. }
            | Self::Progress { .. }
            | Self::Main { .. }
            | Self::LeadPlace { .. }
            // Who leads and what the Human allowed is knowledge about the room. To
            // change it, a request has to pass first.
            | Self::Lead { .. }
            | Self::PolicySet { .. }
            | Self::ChangeAsked { .. }
            | Self::ChangeAnswered { .. }
            | Self::AgentNamed { .. }
            | Self::LeadWait { .. }
            | Self::RoleClosed { .. }
            | Self::DialogClosed { .. }
            // The Human can always say no.
            | Self::Decision { allow: false, .. }
            | Self::DialogAnswer {
                reply: DialogReply::Allow(false),
                ..
            }
            | Self::RoleAnswered { allow: false, .. }
            // It says for itself from when on it counts.
            | Self::Later { .. } => Passage::Passes,
            Self::Order { order, .. } => match order {
                Order::Update => Passage::Passes,
                Order::Restart(_) | Order::Start { .. } => Passage::Refused,
            },
            Self::Message(_)
            | Self::Reason { .. }
            | Self::Decision { .. }
            | Self::Answer(_)
            | Self::Question(_)
            | Self::ClipText(_)
            | Self::ClipFiles(_)
            | Self::Dialog(_)
            | Self::DialogAnswer { .. }
            | Self::Task(_) => Passage::Waits,
            Self::RoleAsked { .. } | Self::RoleAnswered { .. } => Passage::Refused,
        }
    }
}

impl PeerMessage {
    pub fn passage(&self) -> Passage {
        match self {
            Self::Hello { .. }
            // Each entry has its own passage.
            | Self::Entries(_)
            | Self::Stored(_)
            | Self::Agents(_)
            | Self::Verifier { .. }
            | Self::Pin { .. }
            | Self::Addresses(_)
            | Self::Facts(_) => Passage::Passes,
            // Sent once the versions are the same, and not before.
            Self::Secret(_) | Self::Tasks(_) => Passage::Waits,
        }
    }
}

impl PeerAsk {
    pub fn passage(&self) -> Passage {
        match self {
            Self::File(_) | Self::Work(_) => Passage::Refused,
        }
    }
}

/// The versions of all machines, once they differ.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Versions {
    /// The newest one in the room, which all others should get. Never older
    /// than what the Human chose on some machine.
    pub target: String,
    pub machines: Vec<MachineVersion>,
    /// The Human said "Not now". It stays, but small.
    #[serde(default)]
    pub later: bool,
    /// All of the Human's machines that can are being updated.
    #[serde(default)]
    pub running: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MachineVersion {
    pub machine: Label,
    /// `None` for one that never said, which means 0.1.1 or older.
    pub version: Option<String>,
    pub is_newest: bool,
    pub online: bool,
    /// Since when it is away, in Unix milliseconds. 0 if it is not known.
    #[serde(default)]
    pub since: u64,
    /// What waits for it, in messages, answers and so on.
    #[serde(default)]
    pub waiting: u32,
    /// Belongs to this other Human, who alone can update it.
    #[serde(default)]
    pub human: Option<Label>,
    #[serde(default)]
    pub update: Option<Update>,
}
