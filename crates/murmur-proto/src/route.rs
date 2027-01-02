//! Finds out who gets a message that the Human wrote without an address: at once, by one
//! question to Claude, or by the router, see `router`.

use std::path::PathBuf;

use murmur_core::{Address, Label, Timestamp};
use serde::{Deserialize, Serialize};

use crate::{EntryId, Failure, Handed, Tune, room::is_false};

/// Clients offer at most this many to choose from.
pub const MAX_PLACES: usize = 6;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "ask", rename_all = "snake_case")]
pub enum RouteAsk {
    /// Chooses among the Human's agents in all rooms of this machine, and sends
    /// nothing. Can take some seconds. `Reply::Routed`.
    Find {
        text: String,
        /// The names of the files that go with it.
        #[serde(default)]
        files: Vec<String>,
    },
    /// `Reply::Router`.
    Show,
    /// Whether the Human wants to see the address before every message.
    Set { always_ask: bool },
    /// The model and the effort with which it chooses. Empty goes back to its own.
    Tune { tune: Tune },
    /// Turns the router on or off. On again also starts a new one in place of one that
    /// could not start. `Reply::Router`.
    Turn { on: bool },
    /// The Human writes to the router. Fails with `route.away` if none runs, and then
    /// `Find` does it. `Reply::Sent`.
    Say {
        text: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        files: Vec<PathBuf>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reply_to: Option<EntryId>,
    },
    /// What the Human and the router wrote, and where messages went. Newest first.
    /// `Reply::Items`.
    Chat {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        before: Option<Timestamp>,
        limit: u16,
    },
    /// All that the router can choose from, on all machines of the Human. For the router,
    /// by its session, or for the Human. Other agents see only their own room.
    /// `Reply::RouteTargets`.
    Places {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        claude_session: Option<String>,
    },
    /// The router hands a message of the Human on. Refused to every other agent.
    /// `Reply::Handed`.
    HandOn {
        claude_session: String,
        message: EntryId,
        room: String,
        to: Address,
        note: String,
    },
    /// The Human sends a message that the router had somewhere else. `Reply::Handed`.
    Elsewhere {
        message: EntryId,
        room: String,
        to: Address,
    },
}

impl RouteAsk {
    /// The Claude that asks, if it says so.
    pub fn claude_session(&self) -> Option<&str> {
        match self {
            Self::Places { claude_session } => claude_session.as_deref(),
            Self::HandOn { claude_session, .. } => Some(claude_session),
            _ => None,
        }
    }
}

/// Where a message went.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandedOn {
    pub handed: Handed,
    /// The agent that got it before did not see it, and does not get it any more.
    #[serde(default, skip_serializing_if = "is_false")]
    pub taken_back: bool,
    /// This one has it already, and keeps it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kept_by: Option<Address>,
}

/// An agent that can get a message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoutePlace {
    /// The ID that `Request::Select` takes. The message is sent in this room.
    pub room: String,
    pub room_name: Label,
    pub to: Address,
    pub leads: bool,
    /// The name of its project.
    pub project: Option<String>,
}

/// Answers `RouteAsk::Find`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Routed {
    /// The best one first. Never empty, and at most `MAX_PLACES`.
    pub places: Vec<RoutePlace>,
    /// Send it to the first one. Otherwise the Human chooses.
    pub sure: bool,
    /// Why nothing could be chosen. The places are then only a list.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure: Option<Failure>,
}
