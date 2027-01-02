//! The rooms of a machine, and the Humans in one of them, for display.

use murmur_core::{Address, Label, MachineId, Policy};
use serde::{Deserialize, Serialize};

use crate::{AgentStatus, PersonChat};

/// One of the rooms that a machine is in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomInfo {
    /// Tells apart two with the same name.
    pub id: String,
    pub name: Label,
    /// The Human who owns it, once they have a name.
    pub owner: Option<Label>,
    /// Whether that is the Human of this machine.
    pub is_own: bool,
    /// Whether the rest of the status is about this one.
    pub is_shown: bool,
    /// Whether the page belongs to it, whose PIN then protects the page.
    #[serde(default)]
    pub has_page: bool,
    /// Whether its tasks are in Plane. To go back to a version before 0.9 ends that.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub has_plane: bool,
    pub machines: usize,
    pub online: usize,
    /// Approvals and questions that wait for this Human.
    pub waiting: usize,
    /// The agents here that take part in it.
    pub agents: Vec<Label>,
    /// Whether this Human has a PIN there. `None` from a daemon with 0.3.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pin_set: Option<bool>,
    /// Whether it has a lead and a worker. `None` for a room of another Human, who
    /// sees to that.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_ready: Option<bool>,
    /// How it works, in short. `None` from a daemon with 0.6.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub brief: Option<RoomBrief>,
    /// Who is in it. Empty for the shown one, where the machines of the status say it,
    /// and from a daemon with 0.7.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub members: Vec<RoomMachine>,
}

/// A machine of a room that is not shown, with what a map says about it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomMachine {
    pub id: MachineId,
    /// It can have another name in each room.
    pub name: Label,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_this: bool,
    pub online: bool,
    /// Whose it is, if it is another Human's than this machine.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_foreign: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub human: Option<Label>,
    pub agents: Vec<RoomAgent>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomAgent {
    pub name: Label,
    pub title: String,
    pub status: AgentStatus,
    /// An error ended its last turn.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_stopped: bool,
    /// How many subagents of it run.
    #[serde(default, skip_serializing_if = "is_none_of")]
    pub subagents: usize,
}

fn is_none_of(count: &usize) -> bool {
    *count == 0
}

/// What a list of rooms says about each of them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomBrief {
    pub lead: Option<Address>,
    /// Between its agents. `None` if each agent's own setting counts.
    pub approval: Option<Policy>,
    pub tasks: bool,
    /// The net the room belongs to.
    pub net: Option<Label>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HumanInfo {
    /// `None` only for an owner who never invited anybody.
    pub name: Option<Label>,
    pub is_owner: bool,
    /// Whether it is the Human of this machine.
    pub is_you: bool,
    pub machines: Vec<Label>,
    /// With this Human. `None` for themselves, and from a daemon with 0.8.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat: Option<PersonChat>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InvitationInfo {
    /// `None` is for another machine of the same Human.
    pub human: Option<Label>,
    /// In Unix milliseconds.
    pub expires: u64,
}
