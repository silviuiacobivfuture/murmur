//! What two people in a room write to each other. Agents take no part in it: no tool, no
//! history and no list of theirs has it.

use murmur_core::{Label, MachineId, Timestamp};
use serde::{Deserialize, Serialize};

use crate::{Attachment, EntryId, HumanId, Knock, LendAnswer, room::is_false};

/// The body of `Event::Personal`, for the machines of two people only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PersonNote {
    Said {
        text: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        attachments: Vec<Attachment>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reply_to: Option<EntryId>,
    },
    /// By a machine of the receiver: it has all that these authors wrote to them, up to
    /// these entries.
    Got { upto: Vec<EntryId> },
    /// The same, and the person looked at it.
    Read { upto: Vec<EntryId> },
}

/// How far a message to a person is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PersonState {
    /// None of their machines has it yet.
    Waits,
    Arrived,
    Read,
}

/// A message between this Human and another person, for display.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersonLine {
    pub id: EntryId,
    pub at: Timestamp,
    /// This Human wrote it.
    pub is_yours: bool,
    /// Where it was written.
    pub machine: Label,
    pub text: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<Attachment>,
    /// The beginning of what it answers, if that is still there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply_to: Option<EntryId>,
    pub state: PersonState,
}

/// What a list of chats says about one with a person. It has no word of it, since also
/// programs read it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersonChat {
    /// Messages of theirs that this Human did not read.
    #[serde(default, skip_serializing_if = "is_none_of")]
    pub unread: usize,
    /// When they wrote the newest of those, in Unix milliseconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wrote_at: Option<u64>,
    /// When either of both wrote last.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_at: Option<u64>,
    /// None of their machines has a version that can show it.
    #[serde(default, skip_serializing_if = "is_false")]
    pub is_outdated: bool,
    /// This Human takes nothing from them.
    #[serde(default, skip_serializing_if = "is_false")]
    pub is_blocked: bool,
    /// When they answered a wish of this Human last, or ended a loan.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answered_at: Option<u64>,
    /// When they asked for an agent, of the newest wish that waits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asked_at: Option<u64>,
}

fn is_none_of(count: &usize) -> bool {
    *count == 0
}

/// What counts between people for good. The body of `Event::Bond`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PersonBond {
    /// Only for the machines of the one who says it: they take nothing from somebody.
    Blocked { who: Option<HumanId>, blocked: bool },
    /// A wish for an agent of the receiver.
    AgentAsked {
        why: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        millis: Option<u64>,
    },
    /// To the one who asked. `seen` is the mark of the wish that was on the screen, as
    /// in `Settled`, so that the answer counts for nothing else.
    Answered {
        wish: EntryId,
        seen: [u8; 32],
        answer: LendAnswer,
    },
    /// By either of both, for good: the wish is taken back or the loan is over.
    Ended { wish: EntryId },
    /// All from here on is only between the machines of one Human. Somebody on the net
    /// asks for something. Written by the machine that they asked.
    Knocked {
        knock: Knock,
        /// The key of their machine.
        from: MachineId,
        /// Who the net says it is: an account, or else an address.
        source: String,
    },
    /// The yes without `no`, or why not. `seen` as in `Answered`.
    KnockAnswered {
        knock: EntryId,
        seen: [u8; 32],
        #[serde(default, skip_serializing_if = "Option::is_none")]
        no: Option<String>,
    },
    /// They took it back.
    KnockBack { knock: EntryId },
    /// Whether others on the net see this room.
    RoomShown { shown: bool },
    SourceBlocked {
        source: String,
        name: Label,
        blocked: bool,
    },
}
