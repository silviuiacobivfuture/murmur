//! What a client asks about other people. All of it is for the Human: agents are refused.

use std::path::PathBuf;

use murmur_core::{Address, Label, Timestamp};
use serde::{Deserialize, Serialize};

use crate::{AroundAsk, AroundReply, Danger, EntryId, PersonLine, ShareLevel, WishInfo};

/// Of one answer.
pub const PERSON_LINES: u16 = 100;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "ask", rename_all = "snake_case")]
pub enum PeopleAsk {
    /// What this Human and a person of the room wrote to each other, newest first.
    /// `PeopleReply::Talk`.
    Talk {
        with: Label,
        /// Only what is older.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        before: Option<Timestamp>,
        limit: u16,
    },
    Write {
        to: Label,
        text: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        files: Vec<PathBuf>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reply_to: Option<EntryId>,
    },
    /// The Human looked at all that this person wrote.
    Seen {
        with: Label,
    },
    /// Takes nothing from a person of the room, or takes it again.
    Block {
        who: Label,
        blocked: bool,
    },
    /// Wishes for agents and loans, of both sides, newest first. `PeopleReply::Wishes`.
    Wishes,
    /// Asks a person of the room for an agent of theirs.
    AskAgent {
        of: Label,
        /// What it is for. Required, since the other one decides by it.
        why: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        millis: Option<u64>,
    },
    /// The yes to a wish. Needs the password of murmur each time, as `ShareAsk::Give`.
    Lend {
        wish: EntryId,
        /// On a machine of this Human.
        agent: Address,
        level: ShareLevel,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        millis: Option<u64>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        trusted: Vec<Danger>,
    },
    Refuse {
        wish: EntryId,
        why: String,
    },
    /// Ends a loan at once, or takes a wish back. Both sides can.
    End {
        wish: EntryId,
    },
    /// About others on the net who share no room.
    Around(AroundAsk),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PeopleReply {
    Talk {
        lines: Vec<PersonLine>,
        /// There are older ones.
        more: bool,
    },
    Written {
        id: EntryId,
    },
    Wishes(Vec<WishInfo>),
    Around(AroundReply),
}
