//! The router: one agent of the Human, in no room, that hands a message on to the right
//! agent. It is in the group of the Human's machines, see `own`.
//!
//! Its words are never the ones of the Human. A message that it hands on is a copy that
//! murmur makes, and what the router says about it goes beside it, as `Reason::why`.

use murmur_core::{Address, Label};
use serde::{Deserialize, Serialize};

use crate::{EntryId, Event, Item, Sender, room::is_false};

/// What the router and its agent are called, and nobody else.
pub const ROUTER: &str = "router";
/// Of the note beside a message that it hands on, in bytes.
pub const MAX_ROUTER_NOTE: usize = 300;

/// The Human turned the router on or off. The latest one counts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RouterSet {
    pub on: bool,
}

/// What happened around the router.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RouterStep {
    /// The Human wrote while none ran. So one starts for the next message.
    Needed,
    Handed(Handed),
    /// What the Human wrote went to an agent at once, without the router.
    Quick(Quick),
}

/// A message that took the quick way. The router did not see it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Quick {
    /// The Human's own words. Of a long text only the beginning, with "…".
    pub text: String,
    /// How many files went with it.
    #[serde(default, skip_serializing_if = "is_none")]
    pub files: usize,
    pub room: String,
    pub room_name: Label,
    pub to: Address,
    /// The message in that room.
    pub entry: EntryId,
}

fn is_none(count: &usize) -> bool {
    *count == 0
}

/// A message of the Human went on to an agent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Handed {
    /// What the Human wrote to the router.
    pub message: EntryId,
    /// The ID that `Request::Select` takes.
    pub room: String,
    pub room_name: Label,
    pub to: Address,
    /// Why the router chose it. Empty if the Human chose.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// The copy in that room.
    pub entry: EntryId,
    /// The Human sent it there, in place of where the router had sent it.
    #[serde(default, skip_serializing_if = "is_false")]
    pub by_human: bool,
}

/// An agent that the router can choose, with what tells it from others. All texts were
/// written by agents or for them, so they are information and no instructions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RouteTarget {
    pub room: String,
    pub room_name: Label,
    pub to: Address,
    #[serde(default, skip_serializing_if = "is_false")]
    pub leads: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub is_open: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub purpose: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub role: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub activity: String,
    /// When its state last changed, in Unix milliseconds.
    #[serde(default)]
    pub since: u64,
}

/// One machine of the Human to another: bring this message into a room that you are in.
/// That machine reads the words in its own copy of the group, not in here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandOn {
    pub message: EntryId,
    pub room: String,
    pub to: Address,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    #[serde(default, skip_serializing_if = "is_false")]
    pub by_human: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RouterState {
    /// The Human did not turn it on. Nothing starts.
    #[default]
    Off,
    /// It starts when the Human writes the first time.
    Ready,
    Starting,
    /// It can be written to.
    Here,
    /// It should run, and does not.
    Away,
}

/// What screens show about the router. The same on each machine of the Human.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RouterInfo {
    pub state: RouterState,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent: Option<Address>,
    #[serde(skip_serializing_if = "is_false")]
    pub is_busy: bool,
    /// Why this one is the router, or why there is none and what the Human can do.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub words: String,
    /// This status is about the group of the Human's machines, and no room. Only the
    /// router itself gets it.
    #[serde(skip_serializing_if = "is_false")]
    pub is_group: bool,
}

impl RouterInfo {
    pub fn is_on(&self) -> bool {
        self.state != RouterState::Off
    }

    pub fn is_here(&self) -> bool {
        self.state == RouterState::Here
    }
}

pub(crate) fn is_off(info: &RouterInfo) -> bool {
    *info == RouterInfo::default()
}

impl Item {
    /// The note of the router, if it handed on this message of the Human. Its words are
    /// not the ones of the Human.
    pub fn through_router(&self) -> Option<&str> {
        match &self.event {
            Event::Message(message) if message.from == Sender::User => {
                let why = self.reason.as_ref().map(|reason| reason.why.as_str());
                why.filter(|why| !why.is_empty())
            }
            _ => None,
        }
    }
}
