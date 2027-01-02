//! What the Human lets their other machines do on one machine, as one yes for all of it.
//! Behind it are the three of `Area`, which can also be set one by one.

use murmur_core::Label;
use serde::{Deserialize, Serialize};

use crate::{Allowed, Area, Failure, StartFolders, room::is_false, start_terms};

impl Area {
    /// In the order in which they are shown.
    pub const ALL: [Self; 3] = [Self::Control, Self::Starts, Self::Ssh];
}

/// What is open on one of the Human's machines.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Permits {
    pub machine: Label,
    #[serde(default, skip_serializing_if = "is_false")]
    pub is_this: bool,
    /// Empty if it did not say, see `problem`.
    pub parts: Vec<Permit>,
    /// Such as that it is offline.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problem: Option<Failure>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Permit {
    pub part: Area,
    pub allowed: Allowed,
    /// What a yes opens, one sentence each. To be shown before the PIN.
    #[serde(default)]
    pub terms: Vec<String>,
}

impl Permit {
    pub fn new(machine: &str, part: Area, allowed: Allowed) -> Self {
        Self {
            part,
            allowed,
            terms: permit_terms(machine, part, &StartFolders::default()),
        }
    }
}

/// What became of one part. Without a problem it is as the Human wants it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Permitted {
    pub part: Area,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problem: Option<Failure>,
}

/// What a yes to one part opens on `machine`, one sentence each.
pub fn permit_terms(machine: &str, part: Area, folders: &StartFolders) -> Vec<String> {
    match part {
        Area::Control => vec![
            format!("Your other machines and your phone can change the settings of {machine}."),
            "They can also change its rooms and its network, and start murmur again there.".into(),
        ],
        Area::Starts => {
            // The rest is for a yes to this alone.
            let mut terms = start_terms(machine, folders);
            terms.truncate(4);
            terms
        }
        Area::Ssh => vec![
            format!("Your other machines can open a terminal on {machine}."),
            "It can do all that you can do there.".into(),
        ],
    }
}
