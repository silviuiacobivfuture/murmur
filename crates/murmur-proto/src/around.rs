//! People on the same net who share no room yet: what they show of themselves, and what
//! they ask each other for. Both is off until the Human turns it on.

use std::net::SocketAddr;

use murmur_core::{Label, MachineId};
use serde::{Deserialize, Serialize};

use crate::{EntryId, Secret};

/// How long a request to join a room waits for an answer.
pub const KNOCK_MILLIS: u64 = 7 * 24 * 60 * 60 * 1000;
/// The same for an agent. It has an invitation in it, which lives no longer.
pub const AGENT_KNOCK_MILLIS: u64 = 24 * 60 * 60 * 1000;
/// Of one source to one Human: so many wait at once, and so many come in a day.
pub const OPEN_KNOCKS: usize = 3;
pub const KNOCKS_A_DAY: usize = 10;
/// Of all sources together in a day.
pub const ALL_KNOCKS_A_DAY: usize = 30;
/// What is shown of a description at most, in bytes.
pub const MAX_ROOM_ABOUT: usize = 500;

/// Asked by a machine that shares no room with this one. Sent as JSON in
/// `JoinerMessage::Net`, so that a later version can add to it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NetQuestion {
    Who,
    /// The same one again asks what became of it.
    Knock(Knock),
    /// Takes it back.
    Back {
        nonce: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Knock {
    /// Only the one who asks knows it. With the key of their machine, it is what the
    /// answer is given for.
    pub nonce: String,
    /// What they call themselves. Nobody checked it.
    pub name: Label,
    pub why: String,
    pub want: KnockWant,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KnockWant {
    /// Into the room with this ID.
    Join { room: String },
    /// An agent, in a room of the one who asks.
    Agent {
        room: Label,
        /// The invitation to it.
        code: Secret,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        millis: Option<u64>,
    },
}

/// Answers a `NetQuestion`, in `HostMessage::Net`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NetAnswer {
    /// Nothing at all is said by somebody who shows neither.
    Person {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<Label>,
        rooms: Vec<NetRoom>,
    },
    Waits,
    No {
        why: String,
    },
    /// The yes to `Join`, with an invitation for this one machine.
    Come {
        code: Secret,
    },
    /// The yes to `Agent`. They come into the room.
    Coming,
    /// Nobody answered in time.
    Expired,
    /// Too many requests, or they take none of this person. It does not say which.
    Busy,
    /// Somebody in that room has this name.
    NameTaken,
    /// The room or the person is not shown any more, or the request is unknown.
    Gone,
}

/// A room as others on the net see it, if its owner allows that.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetRoom {
    pub id: String,
    pub name: Label,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub about: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<Label>,
}

/// A machine of somebody else that shows something.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetPerson {
    /// `None` if only a room is shown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<Label>,
    /// Whose machine it is, as the net itself says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    pub address: SocketAddr,
    pub machine: MachineId,
    pub rooms: Vec<NetRoom>,
}

/// What somebody on the net asks this Human for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KnockInfo {
    pub id: EntryId,
    /// What they call themselves. Nobody checked it.
    pub name: Label,
    /// Who the net says it is: an account, or else an address.
    pub source: String,
    /// Empty for clients that did not show who they are.
    pub why: String,
    /// The room of theirs that the agent is for. `None` to join this room.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_for: Option<Label>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub millis: Option<u64>,
    pub at: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NetState {
    Waits,
    /// It waits, and the other machine cannot be reached now.
    Away,
    Refused,
    /// The yes to join. The Human can enter.
    Ready,
    /// The yes to an agent: the person comes into the room. Then the request goes on there,
    /// as a wish, and is not in this list any more.
    Coming,
    Expired,
    Busy,
    NameTaken,
    Gone,
}

impl NetState {
    /// Whether it is asked again what became of it.
    pub fn is_open(self) -> bool {
        matches!(self, Self::Waits | Self::Away | Self::Coming)
    }

    /// Whether the Human has not been told of it yet.
    pub fn is_answer(self) -> bool {
        !self.is_open()
    }
}

/// What this Human asked somebody on the net for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetAsked {
    pub id: String,
    /// Whom, as they call themselves.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub person: Option<Label>,
    /// The room to join, or the own one where the agent is wanted.
    pub room: Label,
    pub is_agent: bool,
    pub why: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub millis: Option<u64>,
    pub at: u64,
    pub state: NetState,
    /// When that became so.
    pub since: u64,
    /// Why not.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub answer: String,
}

/// Somebody on the net of whom this Human takes nothing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockedSource {
    pub source: String,
    /// What they called themselves.
    pub name: Label,
}

/// Part of `PeopleAsk`, so all of it is for the Human.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "around", rename_all = "snake_case")]
pub enum AroundAsk {
    /// Looks for others on the net. `AroundReply::Found`.
    Look,
    /// The settings and the requests. `AroundReply::Mine`.
    Mine,
    /// Shows others on the net this name, or nothing. For this machine.
    FindMe {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<Label>,
    },
    /// Whether others on the net see the room. Only its owner can say.
    ShowRoom {
        shown: bool,
    },
    /// Asks the owner of a room to let this Human in.
    AskJoin {
        address: SocketAddr,
        machine: MachineId,
        room: NetRoom,
        /// What this Human is called there.
        name: Label,
        why: String,
    },
    /// Asks for an agent in this room. Needs the password, since the person gets an
    /// invitation.
    AskAgent {
        address: SocketAddr,
        machine: MachineId,
        /// What they call themselves, and are called in the room.
        of: Label,
        why: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        millis: Option<u64>,
    },
    /// Takes a request back, or removes an answer that was read.
    Back {
        id: String,
    },
    /// Goes into the room that was asked for, after the yes.
    Enter {
        id: String,
        /// What this machine is called there.
        machine: Label,
    },
    /// The yes. To join, they get an invitation. For an agent, this machine goes into
    /// their room. Needs the password.
    Yes {
        knock: EntryId,
    },
    No {
        knock: EntryId,
        why: String,
        /// Takes nothing more of this source.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        block: bool,
    },
    Unblock {
        source: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AroundReply {
    Found {
        people: Vec<NetPerson>,
        /// Computers of others on the net that showed nothing.
        silent: usize,
    },
    Mine {
        /// The name that others on the net see.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<Label>,
        /// Whether they see this room. `None` if its owner is somebody else.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        shown: Option<bool>,
        asked: Vec<NetAsked>,
        knocks: Vec<KnockInfo>,
        blocked: Vec<BlockedSource>,
    },
}

/// For who tells the Human about it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetTimes {
    /// When somebody on the net last asked for something that still waits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asked: Option<u64>,
    /// When somebody on the net last answered this Human.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answered: Option<u64>,
}

impl NetTimes {
    pub(crate) fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}
