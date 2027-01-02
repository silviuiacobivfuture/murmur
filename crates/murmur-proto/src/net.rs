//! Trusted nets: the Tailscale and Headscale networks a room may live on.

use murmur_core::Label;
use serde::{Deserialize, Serialize};

const MAX_PART: usize = 300;

/// One network, as every machine's Tailscale client describes it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct NetId {
    /// The address of its control server.
    pub server: String,
    /// The network's name on that server.
    pub tailnet: String,
}

impl NetId {
    /// Whether it can be stored and shown. It may come from another machine.
    pub fn is_valid(&self) -> bool {
        let fits = |part: &str| {
            !part.is_empty() && part.len() <= MAX_PART && !part.chars().any(char::is_control)
        };
        fits(&self.server) && fits(&self.tailnet)
    }
}

/// A net that the Human trusts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetInfo {
    pub name: Label,
    pub id: NetId,
    /// The machines that may work on it.
    pub machines: Vec<Label>,
}

/// A network that this machine's client is logged in to, trusted or not.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FoundNet {
    pub tailnet: String,
    pub nickname: String,
    pub is_active: bool,
    /// Its name, if it is trusted.
    pub trusted: Option<Label>,
}

/// Answers `Request::Nets`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Nets {
    pub trusted: Vec<NetInfo>,
    /// The net the room belongs to. Rooms from before 0.1.4 have none.
    #[serde(rename = "session")]
    pub room: Option<Label>,
    /// The network this machine is on now.
    pub active: Option<NetId>,
    /// Empty if the client does not tell.
    pub found: Vec<FoundNet>,
}

/// What the Human may change, always with the murmur password.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "change", rename_all = "snake_case")]
pub enum NetChange {
    /// Trusts the network this machine is on now.
    Add {
        name: Label,
    },
    Rename {
        net: Label,
        name: Label,
    },
    Remove {
        net: Label,
    },
    /// Lets a machine work on a net, or no longer.
    Allow {
        net: Label,
        machine: Label,
        allowed: bool,
    },
    /// Moves only the room itself. Every machine then has to switch.
    Move {
        net: Label,
    },
    /// Switches this machine's Tailscale client.
    Use {
        net: Label,
    },
    /// Puts a net into the list that one of the Human's machines is signed in to.
    AddFound {
        net: NetId,
        name: Label,
    },
    /// Moves a room, and switches its machines. The Human saw the preview.
    MoveRoom {
        room: String,
        net: Label,
        /// Machines that are not switched.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        stay: Vec<Label>,
        /// See `MovePreview::mark`.
        mark: String,
    },
    /// Takes the last move back that began on this machine.
    MoveBack,
}
