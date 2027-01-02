//! Finds out who gets a message that the Human wrote without an address.

use murmur_core::{Address, Label};
use serde::{Deserialize, Serialize};

use crate::{Failure, Tune};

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
