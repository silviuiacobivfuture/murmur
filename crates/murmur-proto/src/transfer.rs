//! What is on its way, and who looks at it.

use std::net::IpAddr;

use murmur_core::Label;
use serde::{Deserialize, Serialize};

use crate::Failure;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    Sending,
    Receiving,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Moving {
    Message,
    Clip,
    File,
}

/// Data on its way between this machine and another. It is complete when
/// `done` equals `total`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Transfer {
    /// Stays the same for all updates about one transfer.
    pub id: u64,
    pub direction: Direction,
    pub what: Moving,
    pub machine: Label,
    /// A file name, or empty.
    pub name: String,
    pub done: u64,
    pub total: u64,
    pub failed: bool,
    /// The file, if it is a picture that `Request::Preview` may show.
    #[serde(default)]
    pub picture: Option<[u8; 32]>,
    /// The Human stopped it here. `failed` is set too, for older programs.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cancelled: bool,
    /// Why it failed. Older programs do not say it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<Box<Failure>>,
}

/// `Request::Transfers`: about a file, by the ID of its transfer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "ask", rename_all = "snake_case")]
pub enum TransferAsk {
    /// Stops it. murmur does not fetch this file by itself any more.
    Cancel { id: u64 },
    /// Fetches the rest of a file that stopped on its way to this machine.
    Again { id: u64 },
}

/// The last time a device reached the web page, paired or not.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Visit {
    pub address: IpAddr,
    /// Unix milliseconds.
    pub at: u64,
}

/// A paired phone or browser.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Device {
    pub name: Label,
    /// Unix milliseconds.
    pub since: u64,
    /// The machine whose code or pass let it in, if it was another one.
    pub through: Option<Label>,
}
