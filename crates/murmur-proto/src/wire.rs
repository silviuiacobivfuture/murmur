//! Messages between machines.

mod agents;

use std::{fmt, net::SocketAddr};

use murmur_core::{Entry, Label, MachineId, Timestamp, VersionVector};
use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::{
    AgentInfo, HumanId, Opening, Packed, PlaneSeat, SharedAccounts, SharedTasks, SignsTold,
};

/// Raised only for changes that older versions cannot read.
///
/// 0.9 has the one of 0.8, and the two stay connected, so that one can ask the other to update:
///
/// - An entry of the log travels as bytes. An older version keeps an event that it cannot read,
///   passes it on, and reads it after its own update.
/// - `Facts` are JSON. Each side leaves out what it does not know.
/// - `PeerMessage::Signs` and `Accounts`, and the new form of `Secret`, would end the connection.
///   They go only to a machine that said on this connection that it has the same version.
/// - `JoinerMessage::Net` goes to machines on the net on a connection of its own.
pub const PROTOCOL: u16 = 5;
/// The first protocol with `PeerMessage::Facts`.
pub const FACTS_PROTOCOL: u16 = 2;
/// The first protocol that knows of invited Humans. A room that has any is
/// closed to older versions, since they would show everyone everything.
pub const GUESTS_PROTOCOL: u16 = 3;
/// The first protocol where a stream begins with a `PeerAsk`. Before that it
/// begins with a `FileRequest`.
pub const WORK_PROTOCOL: u16 = 4;
/// The first protocol with `PeerMessage::Secret` and `PeerMessage::Tasks`.
pub const TASKS_PROTOCOL: u16 = 5;
/// The oldest protocol this version still speaks.
pub const OLDEST_PROTOCOL: u16 = 1;

/// The very first message in each direction. Its form never changes, so that
/// any two versions can tell whether they understand each other.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Greeting {
    pub oldest: u16,
    pub newest: u16,
}

/// Which side must be updated before two machines can talk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outdated {
    This,
    Other,
}

impl Greeting {
    pub const OWN: Self = Self {
        oldest: OLDEST_PROTOCOL,
        newest: PROTOCOL,
    };

    /// The highest protocol both sides speak.
    pub fn agree(self, other: Self) -> Result<u16, Outdated> {
        let version = self.newest.min(other.newest);
        if version >= self.oldest.max(other.oldest) {
            Ok(version)
        } else if self.newest < other.oldest {
            Err(Outdated::This)
        } else {
            Err(Outdated::Other)
        }
    }
}

/// A signed log entry in transit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireEntry {
    pub author: MachineId,
    pub sequence: u64,
    pub timestamp: Timestamp,
    pub lasting: bool,
    pub hash: [u8; 32],
    /// Two halves, because serde has no built-in support for 64-byte arrays.
    signature: ([u8; 32], [u8; 32]),
    /// Empty if the sender has deleted it.
    pub body: Vec<u8>,
}

impl From<Entry> for WireEntry {
    fn from(entry: Entry) -> Self {
        let mut signature = ([0; 32], [0; 32]);
        signature.0.copy_from_slice(&entry.signature[..32]);
        signature.1.copy_from_slice(&entry.signature[32..]);
        Self {
            author: entry.author,
            sequence: entry.sequence,
            timestamp: entry.timestamp,
            lasting: entry.lasting,
            hash: entry.hash,
            signature,
            body: entry.body,
        }
    }
}

impl From<WireEntry> for Entry {
    fn from(entry: WireEntry) -> Self {
        let mut signature = [0; 64];
        signature[..32].copy_from_slice(&entry.signature.0);
        signature[32..].copy_from_slice(&entry.signature.1);
        Self {
            author: entry.author,
            sequence: entry.sequence,
            timestamp: entry.timestamp,
            lasting: entry.lasting,
            hash: entry.hash,
            signature,
            body: entry.body,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum PeerMessage {
    /// Follows the `Greeting` in each direction.
    Hello {
        name: Label,
        versions: VersionVector,
        /// The sender's time in Unix milliseconds, to notice wrong clocks.
        clock: u64,
    },
    /// Entries the receiver lacks, in order for each author.
    Entries(Vec<WireEntry>),
    /// Everything the sender has stored. Lets the peer stop resending.
    Stored(VersionVector),
    /// The sender's current agents. Replaces its previous list.
    Agents(#[serde(with = "agents")] Vec<AgentInfo>),
    /// The password verifier. The latest change wins.
    Verifier { changed: u64, bytes: Vec<u8> },
    /// The PIN's hash, or `None` if there is no PIN. The latest change wins.
    Pin { changed: u64, hash: Option<Vec<u8>> },
    /// Where the sender reaches other members, for machines that cannot find
    /// each other. Only a hint: the key is checked on connecting.
    Addresses(Vec<(MachineId, SocketAddr)>),
    /// `Facts` as JSON, so that later versions can add to them. Only for
    /// machines that speak `FACTS_PROTOCOL`. Replaces the previous ones.
    Facts(String),
    /// The sender's part in asking Plane, for the Human's machines in the room. Until
    /// 0.8 the key was here. From `TASKS_PROTOCOL` on, with the same version.
    Secret(Packed<PlaneSeat>),
    /// All open tasks, from the machine that asks Plane to the Human's others.
    /// Replaces the previous ones. Under the same conditions.
    Tasks(Packed<SharedTasks>),
    /// How the sender is, and whom it reaches. Only in the group of the Human's machines,
    /// and only to one with the same version. New after 0.8.0.
    Signs(Packed<SignsTold>),
    /// The accounts of Plane with their keys. Only between the Human's own machines,
    /// outside all rooms, with the same version.
    Accounts(Packed<SharedAccounts>),
}

/// First message on a stream that asks for something, from `WORK_PROTOCOL` on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum PeerAsk {
    File(FileRequest),
    /// `PeerWork` as JSON. Answered by one `WorkAnswer`.
    Work(String),
    /// What the Human may have to prove. New after 0.6.0.
    Proven(Opening),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum WorkAnswer {
    /// `PeerWorkReply` as JSON.
    Given(String),
    Refused(WorkRefusal),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WorkRefusal {
    /// There is no such agent, it is not enabled, or it is none of the asker's
    /// business. These look the same from outside.
    Unknown,
    /// The room has no PIN, which reading from another machine requires.
    PinNeeded,
    /// Too many are asking at once.
    Busy,
}

/// Asks for a file. Before `WORK_PROTOCOL` it is the first message on its stream. The answer is a `FileAnswer`
/// followed by the contents from `offset`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileRequest {
    pub hash: [u8; 32],
    pub offset: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum FileAnswer {
    Follows,
    Missing,
}

/// Sent by a machine that is not in the room.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum JoinerMessage {
    Describe,
    /// Starts password pairing.
    Join {
        request: Vec<u8>,
    },
    /// Proves knowledge of the password.
    Prove {
        finalization: Vec<u8>,
        name: Label,
    },
    /// As `Join`, by a machine that was not told which room this is.
    JoinUnseen {
        request: Vec<u8>,
    },
    /// As `Describe`, for all rooms of the other machine.
    DescribeAll,
    /// As `JoinUnseen`, with the secret of an invitation as the password.
    UseInvitation {
        id: [u8; 8],
        request: Vec<u8>,
    },
    /// Whose machine it is, see `HostMessage::Own`.
    DescribeOwn,
    /// A `NetQuestion` of somebody who shares no room, as JSON.
    Net(String),
}

/// Answers to a `JoinerMessage`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum HostMessage {
    Offer {
        room: [u8; 16],
        name: Label,
        machine: Label,
    },
    Challenge {
        response: Vec<u8>,
    },
    Welcome {
        founder: MachineId,
    },
    Throttled {
        retry_after_secs: u64,
    },
    Rejected,
    /// This machine has no room, or does not offer it to the asker.
    Nothing,
    /// As `Welcome`, after `JoinUnseen`. The password has been proved by now.
    Admitted {
        room: [u8; 16],
        name: Label,
        founder: MachineId,
    },
    /// Each room's ID and name, and what the machine is called in it.
    Offers(Vec<([u8; 16], Label, Label)>),
    /// The invitation was used, cancelled or never made here, or is too old.
    NoInvitation,
    /// As `Admitted`, as a further machine of this invited Human.
    AdmittedAs {
        room: [u8; 16],
        name: Label,
        founder: MachineId,
        human: HumanId,
    },
    /// The group of the Human's machines, for `Join`. A stranger is told only the ID.
    Own {
        group: [u8; 16],
        name: Option<Label>,
        machines: Vec<Label>,
    },
    /// A `NetAnswer`, as JSON.
    Net(String),
}

/// The bytes a machine signs for a log entry. The hash stands for the body, so
/// the signature can still be checked once the body is gone. Every field has a
/// fixed length, so no two entries share an encoding.
pub fn signing_bytes(room: &[u8; 16], entry: &Entry) -> Vec<u8> {
    [
        b"murmur-entry-v2".as_slice(),
        room,
        &entry.author.0,
        &entry.sequence.to_le_bytes(),
        &entry.timestamp.millis.to_le_bytes(),
        &entry.timestamp.counter.to_le_bytes(),
        &[u8::from(entry.lasting)],
        &entry.hash,
    ]
    .concat()
}

/// The bytes do not form a valid message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WireError;

impl fmt::Display for WireError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the message is not valid")
    }
}

impl std::error::Error for WireError {}

pub fn encode<T: Serialize>(value: &T) -> Result<Vec<u8>, WireError> {
    postcard::to_stdvec(value).map_err(|_| WireError)
}

/// Rejects trailing bytes as well as malformed input.
pub fn decode<T: DeserializeOwned>(bytes: &[u8]) -> Result<T, WireError> {
    match postcard::take_from_bytes(bytes) {
        Ok((value, [])) => Ok(value),
        _ => Err(WireError),
    }
}

#[cfg(test)]
mod tests;
