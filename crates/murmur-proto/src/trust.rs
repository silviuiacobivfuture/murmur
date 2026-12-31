//! What the Human's machines tell each other so that phones can open their pages
//! over https. Nothing of it is secret: keys stay on the machine that made them.

use murmur_core::MachineId;
use serde::{Deserialize, Serialize};

/// The part of a machine in the phone app. Fields may be added at any time.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TrustFacts {
    /// Whether the Human wants the phone app, and when they said so in Unix
    /// milliseconds. The newest counts on every machine.
    pub wanted: bool,
    pub changed: u64,
    /// The public half of its key, in base64, if it needs a certificate.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub asks: Option<String>,
    /// What phones have to know to open its page, first the one in use. A second
    /// one follows it when that ends.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub authorities: Vec<PageAuthority>,
    /// What it signed for the others, until they have it.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub signed: Vec<SignedFor>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageAuthority {
    /// Its certificate, as DER in base64. Its key is gone.
    pub certificate: String,
    /// In Unix milliseconds.
    pub until: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignedFor {
    pub machine: MachineId,
    /// As in `TrustFacts::asks`.
    pub key: String,
    /// As DER in base64.
    pub certificate: String,
    pub authority: PageAuthority,
}
