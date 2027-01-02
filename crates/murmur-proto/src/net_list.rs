//! The one list of nets of the Human, and each of their machines on each net. All screens
//! take their words from here. The page has a copy.

use murmur_core::{Label, MachineId};
use serde::{Deserialize, Serialize};

use crate::{NetId, RoomMove};

/// Of each machine at most, as it tells the others.
pub const MAX_SIGNED_IN: usize = 32;

/// A network that the Tailscale client of a machine is signed in to. The client tells the
/// server only of the one that is active, so murmur knows it once it was.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct SignedIn {
    pub tailnet: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server: Option<String>,
}

impl SignedIn {
    pub fn id(&self) -> Option<NetId> {
        Some(NetId {
            server: self.server.clone()?,
            tailnet: self.tailnet.clone(),
        })
    }

    /// Whether it can be this net, as far as is known.
    pub fn may_be(&self, net: &NetId) -> bool {
        let server = self.server.as_ref();
        self.tailnet == net.tailnet && server.is_none_or(|server| *server == net.server)
    }
}

impl From<NetId> for SignedIn {
    fn from(net: NetId) -> Self {
        Self {
            tailnet: net.tailnet,
            server: Some(net.server),
        }
    }
}

/// What a machine tells the Human's others about its nets.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnNets {
    /// Its key among them.
    pub machine: MachineId,
    /// When this was so, in Unix milliseconds.
    pub at: u64,
    /// One for now. Later a machine may use several.
    pub active: Vec<NetId>,
    pub signed_in: Vec<SignedIn>,
    /// Its Tailscale tells `signed_in`, and lets murmur switch.
    pub is_told: bool,
    /// The Human does not want these offered as new.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ignored: Vec<SignedIn>,
    /// The net of each room that it is in.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rooms: Vec<RoomNet>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomNet {
    pub room: [u8; 16],
    pub net: NetId,
}

/// A machine on one net.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NetCondition {
    Active,
    SignedIn,
    NotSignedIn,
    /// Its Tailscale does not tell murmur.
    NotTold,
    /// It never said anything: it has an older murmur, or was not on since.
    Silent,
    /// It is signed in to a net with this name, which can also be another one.
    Unclear,
}

impl NetCondition {
    pub fn words(self) -> &'static str {
        match self {
            Self::Active => "active now",
            Self::SignedIn => "signed in",
            Self::NotSignedIn => "not signed in",
            Self::NotTold | Self::Silent => "unknown",
            Self::Unclear => "perhaps signed in",
        }
    }

    /// Why that is not known, and what to do.
    pub fn about(self) -> Option<&'static str> {
        match self {
            Self::NotTold => Some(
                "Tailscale on that machine does not tell murmur its nets. On Linux, run `sudo \
                 tailscale set --operator=$USER` there.",
            ),
            Self::Silent => {
                Some("That machine did not say it yet. Switch it on, and update murmur on it.")
            }
            Self::Unclear => Some(
                "Two nets have the same name there. Switch to it once on that machine, then \
                 murmur knows which one it is.",
            ),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetMachine {
    pub name: Label,
    pub is_this: bool,
    pub online: bool,
    /// The last known one if it is away.
    pub state: NetCondition,
    /// When it was here last, in Unix milliseconds. `None` if it is here, or if nobody knows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seen: Option<u64>,
    /// The Human took it off this net.
    #[serde(default, skip_serializing_if = "is_false")]
    pub is_off: bool,
}

fn is_false(value: &bool) -> bool {
    !value
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetsRoom {
    pub id: String,
    pub name: Label,
    /// This machine is in it, so it can be moved from here.
    pub is_here: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetLine {
    pub name: Label,
    pub id: NetId,
    /// Those of the Human that belong to it.
    pub rooms: Vec<NetsRoom>,
    pub machines: Vec<NetMachine>,
}

/// A network that machines are signed in to, and that is not in the list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewNet {
    pub net: SignedIn,
    pub machines: Vec<Label>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub is_ignored: bool,
}

/// What a net needs that is found but cannot be added yet.
pub const NEVER_ACTIVE: &str = "murmur does not know its server yet. Switch to it once on that machine with `tailscale \
     switch`. Then you can add it.";

/// A room of somebody else, who alone decides about its net.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuestNet {
    pub room: Label,
    pub net: Option<Label>,
}

/// Answers `LoginAsk::Nets`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct NetList {
    pub nets: Vec<NetLine>,
    pub new: Vec<NewNet>,
    /// Rooms from before there were nets.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub without: Vec<NetsRoom>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub guest: Vec<GuestNet>,
    /// The last move that began on this machine.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub moving: Option<RoomMove>,
}

/// Of the Human, from one of their machines to another. Both need the shown password or
/// an ID that only the one that asked has.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PeerNet {
    /// Switch to this net. The machine goes back by itself unless `Keep` comes in time.
    Switch {
        net: NetId,
        name: Label,
        /// The room that moves there.
        room: [u8; 16],
    },
    Keep {
        id: String,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_net_without_a_server_can_be_each_one_with_its_name() {
        let id = NetId {
            server: "https://a.example".into(),
            tailnet: "one".into(),
        };
        let known = SignedIn::from(id.clone());
        let unknown = SignedIn {
            server: None,
            ..known.clone()
        };
        assert!(known.may_be(&id) && unknown.may_be(&id));
        assert_eq!((known.id(), unknown.id()), (Some(id.clone()), None));
        let other = NetId {
            server: "https://b.example".into(),
            ..id
        };
        assert!(!known.may_be(&other) && unknown.may_be(&other));
    }

    #[test]
    fn what_is_not_known_says_what_to_do() {
        for state in [
            NetCondition::NotTold,
            NetCondition::Silent,
            NetCondition::Unclear,
        ] {
            assert!(state.about().is_some());
        }
        assert!(NetCondition::Active.about().is_none());
    }
}
