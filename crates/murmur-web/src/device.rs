//! What is kept of a device that is signed in.

use murmur_core::{Label, MachineId, Timestamp};
use murmur_proto::PhoneId;
use serde::{Deserialize, Serialize};

use crate::signature::PhoneKey;

/// What is stored about a signed-in phone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Phone {
    pub name: Label,
    pub token_hash: [u8; 32],
    /// Unix milliseconds.
    pub paired: u64,
    /// The same on every machine that the phone gets into. `None` if an older
    /// version let it in, until `Phones::identify`.
    #[serde(default)]
    pub id: Option<PhoneId>,
    /// `None` if it signed in on this machine itself, or by an older version.
    #[serde(default)]
    pub given: Option<Given>,
    /// With it, its cookie alone opens nothing here. `None` without https.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<PhoneKey>,
    /// When it was last here, to the hour. 0 if an older version did not note it. A
    /// device that stays away for 30 days has to sign in again.
    #[serde(default)]
    pub used: u64,
}

/// The pass that let a phone in. The access ends with the machine that gave it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Given {
    pub by: MachineId,
    pub at: Timestamp,
}

/// Keeps the list of phones across restarts. The daemon implements it. Calls
/// may block, and errors are shown to the Human as the reason.
pub trait PhoneStore: Send + Sync {
    fn load(&self) -> Result<Vec<Phone>, String>;
    /// Replaces the whole list.
    fn save(&self, phones: &[Phone]) -> Result<(), String>;
    /// A device got to the page that was not seen since it was turned on.
    fn visited(&self) {}
}
