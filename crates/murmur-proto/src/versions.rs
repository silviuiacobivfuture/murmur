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

use crate::{DialogReply, Event, Order, PeerAsk, PeerMessage, Update, moving::is_before_0_9};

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
            Self::Settled(settled) => settled.plain().passage(),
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
            | Self::RoomSet { .. }
            | Self::Context(_)
            | Self::Altered(_)
            | Self::Template { .. }
            | Self::ConversationRemoved { .. }
            | Self::UpdateAnswered { .. }
            | Self::Progress { .. }
            // Like a no.
            | Self::TakenBack { .. }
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
            | Self::LeadStep(_)
            | Self::LeadNotes(_)
            | Self::RouterSet(_)
            | Self::Routed(_)
            // An end of access must never wait. To use it, a request has to pass first.
            | Self::Shared { .. }
            | Self::GuestDid { .. }
            // Two people write to each other, whatever version either has.
            | Self::Personal { .. }
            | Self::Bond { .. }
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
            | Self::ToSubagent { .. }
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
            Self::Secret(_) | Self::Tasks(_) | Self::Accounts(_) | Self::Signs(_) => Passage::Waits,
        }
    }
}

impl PeerAsk {
    pub fn passage(&self) -> Passage {
        match self {
            Self::File(_) | Self::Work(_) | Self::Proven(_) => Passage::Refused,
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

impl Versions {
    /// Until 0.8 the Human chose the lead, and since 0.9 murmur does. An older machine keeps
    /// what it cannot read, and follows it once it is updated.
    pub fn about_lead(&self) -> Option<&'static str> {
        let mut all = self.machines.iter();
        let is_old = |one: &MachineVersion| one.version.as_deref().is_none_or(is_before_0_9);
        (!is_before_0_9(&self.target) && all.any(is_old)).then_some(
            "A machine from before 0.9 can show another lead until it is updated. The lead that \
             the newer machines show is the right one.",
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MachineVersion {
    pub machine: Label,
    /// `None` for one that does not say, which means 0.1.1 or older. "?" for one
    /// that was away since this machine wants to know.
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
    /// It had a newer one before, so somebody may have wanted that.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub went_back: bool,
}

impl Versions {
    /// What has to happen before work passes between two machines, such as
    /// "until laptop has 0.4.0". `None` if nothing keeps it.
    pub fn until(&self, one: &Label, other: &Label) -> Option<String> {
        let find = |name: &Label| self.machines.iter().find(|m| m.machine == *name);
        let (one, other) = (find(one)?, find(other)?);
        // What a machine that was not heard yet has shows once it is back.
        let is_unknown = |machine: &MachineVersion| machine.version.as_deref() == Some("?");
        if one.version == other.version || is_unknown(one) || is_unknown(other) {
            return None;
        }
        let behind = [one, other].into_iter().filter(|m| !m.is_newest);
        let behind: Vec<_> = behind.map(|m| m.machine.as_str()).collect();
        let have = if behind.len() > 1 { "have" } else { "has" };
        Some(format!(
            "until {} {have} {}",
            behind.join(" and "),
            self.target
        ))
    }
}

impl crate::Status {
    /// Why something from this machine waits for another one, if that is because
    /// of their versions. See `Versions::until`.
    pub fn waits_for_version(&self, machine: &Label) -> Option<String> {
        let own = self.machines.iter().find(|machine| machine.is_this)?;
        self.versions.as_ref()?.until(&own.name, machine)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_says_who_has_to_be_updated() {
        let machine = |name: &str, version: &str| MachineVersion {
            machine: name.parse().unwrap(),
            version: Some(version.into()),
            is_newest: version == "0.4.0",
            online: true,
            since: 0,
            waiting: 0,
            human: None,
            update: None,
            went_back: false,
        };
        let versions = Versions {
            target: "0.4.0".into(),
            machines: vec![
                machine("desk", "0.4.0"),
                machine("nas", "0.4.0"),
                machine("laptop", "0.3.1"),
                machine("old", "0.2.2"),
                machine("away", "?"),
            ],
            later: false,
            running: false,
        };
        let until =
            |one: &str, other: &str| versions.until(&one.parse().unwrap(), &other.parse().unwrap());
        assert_eq!(until("desk", "nas"), None);
        assert_eq!(until("desk", "away"), None);
        for (one, other) in [("desk", "laptop"), ("laptop", "desk")] {
            assert_eq!(until(one, other).unwrap(), "until laptop has 0.4.0");
        }
        assert_eq!(
            until("laptop", "old").unwrap(),
            "until laptop and old have 0.4.0"
        );
    }
}
