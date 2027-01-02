//! The machines of one Human, as a group beside the rooms, and their one password.
//!
//! The group holds the password, and which machine is in which room. It opens no room by
//! itself: a machine gets into one only while the password is proven.

use std::net::{IpAddr, SocketAddr};

use murmur_core::{Label, MachineId};
use serde::{Deserialize, Serialize};

use crate::{
    BackupPiece, EntryId, Failure, HandOn, Handed, LogRecord, LogWanted, MovePreview, NetList,
    OwnNets, PeerNet, RouteTarget, Secret, SignedIn,
};

/// Rooms of machines that are told to others at most.
pub const MAX_OWN_MACHINES: usize = 64;
/// How long a new password waits if nobody typed the old one.
pub const FORGOTTEN_MILLIS: u64 = 24 * 60 * 60 * 1000;
/// How long a machine that logged in may still get into the rooms that were chosen.
pub const TICKET_MILLIS: u64 = 24 * 60 * 60 * 1000;

/// What a machine tells about the group. In a room only the first two parts, and only to
/// machines of the same Human.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct OwnFacts {
    pub group: [u8; 16],
    /// Marks the password without telling it: the hash of what checks it.
    pub password: [u8; 32],
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub machines: Vec<OwnRooms>,
    /// Oldest first.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub changes: Vec<PasswordChange>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub forgotten: Vec<Forgotten>,
    /// Those of `forgotten` that somebody stopped, or that are over.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub stopped: Vec<[u8; 16]>,
    /// Somebody tries passwords at this machine.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub guessed: Option<Guessed>,
    /// Which nets each machine is signed in to.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub nets: Vec<OwnNets>,
}

/// Many wrong passwords or invitations in a day, more than typing errors explain.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Guessed {
    /// Whose door it was.
    pub machine: Label,
    /// Where the last one came from.
    pub from: IpAddr,
    /// When, in Unix milliseconds.
    pub at: u64,
}

/// In which rooms a machine is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnRooms {
    /// Its key in the group.
    pub machine: MachineId,
    /// When this was so, in Unix milliseconds.
    pub at: u64,
    pub rooms: Vec<OwnRoom>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnRoom {
    pub id: [u8; 16],
    pub name: Label,
    /// The Human made it, and was not invited.
    pub is_own: bool,
    /// The key of the machine in this room, so that it can be removed there too.
    pub machine: MachineId,
}

/// A new password, signed with a key that only the old one gives. So a machine that was
/// off believes it, and somebody who took a machine cannot make one.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PasswordChange {
    /// The key of the old password, and of the new one.
    pub before: MachineId,
    pub key: MachineId,
    pub verifier: Vec<u8>,
    pub signature: Vec<u8>,
}

impl PasswordChange {
    /// What is signed.
    pub fn bytes(&self) -> Vec<u8> {
        let parts = [
            b"murmur-password-v1".as_slice(),
            &self.before.0,
            &self.key.0,
            &self.verifier,
        ];
        parts.concat()
    }
}

/// A new password by somebody who forgot the old one. It counts after a day, on each
/// machine from when it heard of it, unless somebody stops it.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Forgotten {
    pub id: [u8; 16],
    /// Where it was typed.
    pub machine: Label,
    pub key: MachineId,
    pub verifier: Vec<u8>,
}

/// Lets a machine that logged in into rooms whose machines were off, signed with the key
/// of the password.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ticket {
    /// The key of that machine in the group. Nobody else can use it.
    pub machine: MachineId,
    pub key: MachineId,
    pub rooms: Vec<[u8; 16]>,
    /// In Unix milliseconds.
    pub until: u64,
    pub signature: Vec<u8>,
}

impl Ticket {
    pub fn bytes(&self) -> Vec<u8> {
        let mut bytes = b"murmur-ticket-v1".to_vec();
        bytes.extend(self.machine.0);
        bytes.extend(self.key.0);
        bytes.extend(self.until.to_le_bytes());
        for room in &self.rooms {
            bytes.extend(room);
        }
        bytes
    }
}

macro_rules! hides_the_verifier {
    ($($kind:ident)+) => {
        $(impl std::fmt::Debug for $kind {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(concat!(stringify!($kind), "(..)"))
            }
        })+
    };
}
hides_the_verifier!(PasswordChange Forgotten Ticket);

/// One machine to another of the same Human.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PeerOwn {
    /// In a room: "we have the same password, so take me into your group". The proof needs
    /// what checks the password, and counts for this connection only. The mark in
    /// `OwnFacts` proves nothing, since every machine of the room hears it.
    TakeIn { proof: [u8; 32] },
    /// In the group: let me into this room. Needs the password.
    Enter { room: [u8; 16] },
    /// The same later, for a machine that was off then.
    EnterLater { room: [u8; 16], ticket: Ticket },
    /// The password changed. Needs the one of before.
    Changed { verifier: Vec<u8>, key: MachineId },
    /// In the group: your log. The machine that asks compared the password.
    Log(LogWanted),
    /// In the group: keep these critical records of mine, in case I am gone. Answered by
    /// the number of the last one that you have, also if there are none here.
    Keep(Vec<LogRecord>),
    /// As `Log`, for an agent there. Refused if the Human turned that off. New after 0.8.0.
    AgentLog(LogWanted),
    /// In the group: who can get a message in the rooms that you are in. New after 0.8.0.
    Places,
    /// In the group: bring a message of the Human to the router into a room that you are in.
    HandOn(HandOn),
    /// In the group: take the copy of a message back, if its agent does not have it yet.
    TakeBack { room: String, entry: EntryId },
    /// In the group: keep this backup of mine. Answered by how many bytes of it are there.
    Backup(BackupPiece),
    /// In the group: about the nets of this machine. New after 0.8.0.
    Net(PeerNet),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PeerOwnAnswer {
    /// The code of an invitation for a machine of the same Human.
    Come(Secret),
    /// The same for `TakeIn`. Whoever asked goes there only if the proof is right too.
    Taken {
        code: Secret,
        proof: [u8; 32],
    },
    Done,
    Log(Vec<LogRecord>),
    Kept(u64),
    Places(Vec<RouteTarget>),
    Handed(Handed),
    TakenBack(bool),
    /// It switches now. `PeerNet::Keep` with this ID has to come within so many seconds.
    Switches {
        id: String,
        seconds: u64,
    },
}

/// The password of the Human, their machines, and logging in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "ask", rename_all = "snake_case")]
pub enum LoginAsk {
    /// The Human sits here, until the computer restarts. Counts for the terminal of the
    /// client, or for its window, and else for this connection. `once`: only for this
    /// connection, for a script.
    In {
        password: Secret,
        #[serde(default, skip_serializing_if = "is_false")]
        once: bool,
    },
    /// Ends that here, or at every place of this machine.
    Out {
        #[serde(default, skip_serializing_if = "is_false")]
        everywhere: bool,
    },
    /// For a window that is logged in: a key with which it stays so, also when it is
    /// closed and opened again. Answered by `LoginReply::Key`.
    Key,
    /// A window shows that key.
    Use { key: Secret },
    /// Answered by `LoginReply::State`.
    Show,
    /// Looks for the Human's machines on other computers.
    Find,
    /// Makes this machine one of theirs. No room opens by that.
    Join {
        through: SocketAddr,
        machine: Label,
        /// The one of those machines.
        password: Secret,
        /// The one of this machine, if it has one. The other one replaces it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        current: Option<Secret>,
    },
    /// The rooms of all their machines.
    Rooms,
    Enter {
        rooms: Vec<[u8; 16]>,
        password: Secret,
    },
    /// Takes a machine out of the group and out of every room.
    Remove { machine: Label, password: Secret },
    /// Another password that counts after a day.
    Forgot { new: Secret },
    /// Ends that.
    Stop,
    /// The list of nets, and each machine on each.
    Nets,
    /// What moving a room would do. Changes nothing.
    NetPreview {
        room: String,
        net: Label,
        /// Machines that are not to be switched.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        stay: Vec<Label>,
    },
    /// Does not offer a new net again.
    IgnoreNet { net: SignedIn },
}

impl LoginAsk {
    /// Whether it is about the place of the client itself.
    pub fn is_here(&self) -> bool {
        matches!(
            self,
            Self::Show | Self::In { .. } | Self::Out { .. } | Self::Key | Self::Use { .. }
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "login", rename_all = "snake_case")]
pub enum LoginReply {
    State(LoginInfo),
    Key {
        key: Secret,
    },
    Found {
        humans: Vec<FoundHuman>,
        silent: Vec<SocketAddr>,
    },
    Rooms {
        rooms: Vec<RoomThere>,
    },
    /// The rooms in which the machine could not be removed, by name.
    Removed {
        missed: Vec<Label>,
    },
    Nets(NetList),
    NetPreview(MovePreview),
}

/// What a screen shows about the password and the machines.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LoginInfo {
    /// `false` until there is a password.
    pub has_password: bool,
    /// Whether the Human is logged in where the client is.
    #[serde(skip_serializing_if = "is_false")]
    pub logged_in: bool,
    /// The client is a Claude, or below one. It can never be logged in.
    #[serde(skip_serializing_if = "is_false")]
    pub is_agent: bool,
    /// The room whose password it was before there was one for all.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from_room: Option<Label>,
    pub machines: Vec<OwnMachine>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub forgotten: Vec<ForgottenInfo>,
    /// It changed on another machine while this one was off, and cannot be believed
    /// before somebody types the new one here.
    #[serde(skip_serializing_if = "is_false")]
    pub is_behind: bool,
    /// Machines in a room of this one with another password.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub others: Vec<Label>,
    /// The newest, on any machine of the Human that is there.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub guessed: Option<Guessed>,
}

fn is_false(value: &bool) -> bool {
    !value
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnMachine {
    pub name: Label,
    pub is_this: bool,
    pub online: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ForgottenInfo {
    pub machine: Label,
    /// When the new password counts here, in Unix milliseconds.
    pub counts_at: u64,
}

/// Somebody who can log in, on a machine that was found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FoundHuman {
    pub group: [u8; 16],
    /// What others call them, if anybody does.
    pub name: Option<Label>,
    pub machines: Vec<Label>,
    pub address: SocketAddr,
}

/// A room of the Human, seen from this machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomThere {
    pub id: [u8; 16],
    pub name: Label,
    pub is_own: bool,
    /// The machines in it.
    pub machines: Vec<Label>,
    pub state: RoomState,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoomState {
    /// This machine is in it.
    Here,
    /// It can come in.
    Open,
    /// None of its machines is on.
    Away,
    /// It comes in by itself once one is on, until then.
    Waits {
        until: u64,
    },
    Failed(Failure),
}
