//! Rooms that other machines offer.

use std::net::SocketAddr;

use murmur_core::Label;
use serde::{Deserialize, Serialize};

/// A room on another machine that can be joined.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FoundRoom {
    pub id: [u8; 16],
    pub name: Label,
    pub machine: Label,
    pub address: SocketAddr,
}
