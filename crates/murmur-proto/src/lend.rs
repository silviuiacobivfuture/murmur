//! One person asks another for an agent. The other one says no, or lends one of theirs,
//! with a level of `Share`, until it ends. Either of both can end it.

use std::collections::BTreeSet;

use murmur_core::{Address, Label};
use serde::{Deserialize, Serialize};

use crate::{AgentRef, Danger, EntryId, ShareLevel, room::is_false};

/// How long a wish waits for an answer.
pub const WISH_MILLIS: u64 = 7 * 24 * 60 * 60 * 1000;
/// Of one person to another: so many wait at once, and so many come in a day.
pub const OPEN_WISHES: usize = 3;
pub const WISHES_A_DAY: usize = 10;

/// An agent that a person may use as if it was theirs, within the level.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Loan {
    /// As it was called then. Its machine keeps which Claude that was.
    pub agent: AgentRef,
    pub level: ShareLevel,
    /// In Unix milliseconds, by the clock of the owner. `None` until somebody ends it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<u64>,
    /// What needs no question to the owner, as in `Share`.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub trusted: BTreeSet<Danger>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LendAnswer {
    No { why: String },
    Lent(Loan),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WishState {
    Waits,
    /// Nobody answered in time.
    Expired,
    Refused,
    /// The agent can be used.
    Lent,
    /// The time of the loan is over.
    Over,
    /// Somebody ended it, or took the wish back.
    Ended,
}

/// A wish for an agent and what became of it, for display on both sides.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WishInfo {
    pub id: EntryId,
    /// The other person.
    pub person: Option<Label>,
    /// This Human asked for it.
    pub is_yours: bool,
    /// What the agent is for. It is empty for clients that did not show who they are.
    pub why: String,
    /// How long it is wanted. `None` without an end.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub millis: Option<u64>,
    pub at: u64,
    pub state: WishState,
    /// When that became so.
    pub since: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<Address>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<ShareLevel>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<u64>,
    /// Why not.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub answer: String,
    /// Else the other person did.
    #[serde(default, skip_serializing_if = "is_false")]
    pub ended_by_you: bool,
}
