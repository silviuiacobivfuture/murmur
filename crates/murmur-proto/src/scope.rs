//! Small parts of requests.

use std::fmt;

use murmur_core::{Address, Label};
use serde::{Deserialize, Serialize};

/// Text that must never appear in logs or error messages.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Secret(pub String);

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(..)")
    }
}

/// Which receive policy to change, on any machine in the room.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    /// Every agent on a machine without a policy of its own.
    Machine(Label),
    Agent(Address),
}
