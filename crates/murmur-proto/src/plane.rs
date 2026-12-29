//! What clients see of Plane, where tasks are kept.

use serde::{Deserialize, Serialize};

use crate::{EntryId, Failure, Secret, Task, TaskState, team::is_false};
use murmur_core::MachineId;

/// The ID that Plane gives to everything. `murmur-plane` checks its form.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct PlaneId(pub String);

/// Somebody with an account there. Names in Plane prove nothing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlanePerson {
    pub id: PlaneId,
    pub name: String,
}

/// The connection of a room, for display. Never has the key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaneInfo {
    pub address: String,
    pub workspace: String,
    /// Whose key it is.
    pub account: PlanePerson,
    /// Who counts as the Human.
    #[serde(default)]
    pub you: Option<PlanePerson>,
    /// The machine that asks Plane. `None` while none that has the key is there.
    #[serde(default)]
    pub asker: Option<String>,
    /// The machines that have the key.
    #[serde(default)]
    pub keepers: Vec<String>,
    /// When Plane last answered, in Unix milliseconds.
    #[serde(default)]
    pub at: Option<u64>,
    /// Changes that are not in Plane yet.
    #[serde(default)]
    pub unsent: usize,
    #[serde(default)]
    pub problem: Option<Failure>,
}

/// What the machines that may ask Plane share, see `PeerMessage::Secret`. The
/// latest one wins.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct SharedSecret {
    /// In Unix milliseconds, as for the PIN.
    pub changed: u64,
    /// `None` once Plane is disconnected, or for a machine that no longer
    /// stands in: it deletes the key.
    pub plane: Option<PlaneKey>,
    /// Plane was disconnected. Without this, a machine that never had the key
    /// could not tell that from a new key, which is not for it either.
    #[serde(default, skip_serializing_if = "is_false")]
    pub off: bool,
    /// When somebody last pressed "Refresh" on the machine that sends this, in Unix
    /// milliseconds. The one that asks Plane then looks at once.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refresh: Option<u64>,
    /// Only with the key: which machines the Human let have it, so that they are not
    /// asked for each of them on each machine that has it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub granted: Vec<MachineId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaneKey {
    /// The key is for this one only, and never goes to another.
    pub address: String,
    pub workspace: String,
    pub key: Secret,
    /// Whose key it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<PlanePerson>,
    /// Who counts as the Human.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub you: Option<PlanePerson>,
}

/// See `PeerMessage::Tasks`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharedTasks {
    pub plane: PlaneInfo,
    /// At most `MAX_TASKS`.
    pub tasks: Vec<Task>,
    /// The last entry of each machine that the asker had when it read them. Acts
    /// that were carried out later are not in `tasks` yet. Empty: all are.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub seen: Vec<EntryId>,
    /// Projects that have no place for some states, so that nobody is told that a
    /// task moved to one of them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lacks: Vec<PlaneLack>,
}

/// What a project in Plane lacks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaneLack {
    pub project: PlaneId,
    pub name: String,
    pub states: Vec<TaskState>,
}

/// Answers `CheckPlane`: what a key opens, before anything is kept.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaneCheck {
    /// Such as 1.4.1.
    pub version: String,
    pub account: PlanePerson,
    /// It looks like the Human's own, or can manage the whole workspace. What
    /// agents do there would look as if the Human did it.
    pub is_own_account: bool,
    pub is_admin: bool,
    pub projects: Vec<PlaneProject>,
    /// Everybody who could be the Human.
    #[serde(default)]
    pub people: Vec<PlanePerson>,
    /// What is missing or too wide, with a way out for each.
    #[serde(default)]
    pub findings: Vec<Failure>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaneProject {
    pub id: PlaneId,
    pub key: String,
    pub name: String,
    /// The account can write there. If not, it is only a guest or no member.
    pub writes: bool,
    /// It is in use by a team. The key should open no others.
    #[serde(default)]
    pub connected: bool,
    /// Where work is under way, by the order in Plane. One may stand for Review.
    #[serde(default)]
    pub started: Vec<PlaneState>,
    /// Which of them murmur would take.
    #[serde(default)]
    pub review: Option<PlaneId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaneState {
    pub id: PlaneId,
    pub name: String,
}
