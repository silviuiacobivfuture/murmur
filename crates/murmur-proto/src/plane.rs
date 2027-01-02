//! What clients see of Plane, where tasks are kept.

use std::collections::{BTreeMap, BTreeSet};

use murmur_core::{Label, MachineId};
use serde::{Deserialize, Serialize};

use crate::{EntryId, Failure, PlanePart, Secret, Task, TaskState};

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
    /// The machine that reads the tasks for all. `None` while none that has the key is there.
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
    /// Which of the Human's accounts it is, and what they call it. `None` until the
    /// key is here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub connection: Option<(AccountId, Label)>,
}

/// One account in Plane that the Human gave murmur: a person there, in one workspace of
/// one server. It follows from these three, so that machines which were apart give the
/// same account the same ID.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct AccountId(pub String);

/// An account as the Human's machines keep it. Only in their own encrypted connection,
/// never in a room or a log, see `PeerMessage::Accounts`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaneAccount {
    pub id: AccountId,
    /// As the Human calls it, and when they last did so, in Unix milliseconds.
    pub name: Label,
    pub named: u64,
    /// When the key was typed or deleted. The latest one wins.
    pub changed: u64,
    /// `None` once it is disconnected.
    pub key: Option<PlaneKey>,
    /// The machines that have had this very key, by their ID among the own ones and
    /// with their name then.
    #[serde(default)]
    pub holders: Vec<(MachineId, String)>,
    /// Rooms that had it until 0.8, where each kept a key of its own, and when it was
    /// typed there. Their logs do not name an account.
    #[serde(default)]
    pub rooms: BTreeMap<String, u64>,
    /// Somebody typed it since. Then it is not only what a room had.
    #[serde(default)]
    pub typed: bool,
}

/// What the machines of one Human tell each other about accounts.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharedAccounts {
    pub accounts: Vec<PlaneAccount>,
    /// Rooms that were disconnected until 0.8, and when.
    #[serde(default)]
    pub off: BTreeMap<String, u64>,
    /// The accounts with which the sender reads tasks for a room.
    #[serde(default)]
    pub reads: BTreeSet<AccountId>,
    /// To whom it lends most of its requests to an account.
    #[serde(default)]
    pub lends: BTreeMap<AccountId, MachineId>,
}

/// What a machine says in a room about its part there, see `PeerMessage::Secret`. No
/// key is in it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PlaneSeat {
    /// It has the key for this room, so it writes to Plane itself.
    pub has_key: bool,
    /// Since when it reads the tasks for all, in Unix milliseconds.
    pub reads: Option<u64>,
    /// Plane did not answer it lately.
    pub fails: bool,
    /// When somebody last pressed "Refresh" there. The one that reads then looks at once.
    pub refresh: Option<u64>,
}

/// An account for display. Never has the key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountInfo {
    pub id: AccountId,
    pub name: Label,
    pub address: String,
    pub workspace: String,
    /// Whose key it is.
    pub account: PlanePerson,
    /// The rooms of this machine that use it.
    #[serde(default)]
    pub rooms: Vec<Label>,
    /// The room that this was asked in is one of them.
    #[serde(default)]
    pub here: bool,
    /// The machines that have the key.
    #[serde(default)]
    pub machines: Vec<String>,
    #[serde(default)]
    pub problem: Option<Failure>,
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
    /// What the project has turned off. murmur leaves it out there.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub off: Vec<PlanePart>,
}

/// Answers `CheckPlane`: what a key opens, before anything is kept.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaneCheck {
    /// Such as 1.4.1.
    pub version: String,
    pub account: PlanePerson,
    /// It looks like the Human's own, by its name or its e-mail address.
    pub is_own_account: bool,
    /// It can manage the whole workspace.
    pub is_admin: bool,
    pub projects: Vec<PlaneProject>,
    /// Everybody who could be the Human.
    #[serde(default)]
    pub people: Vec<PlanePerson>,
    /// What is missing or too wide, with a way out for each.
    #[serde(default)]
    pub findings: Vec<Failure>,
}

impl PlaneCheck {
    pub const KEY: &str = "The key can do all that its account can, but no agent gets it, and \
                           agents act only in the projects of their room.";
    pub const SECOND: &str = "For more separation, make a second account for murmur in Plane, \
                              and make the key there.";
    pub const MANAGES: &str = "This account manages the whole workspace, so keep its key as safe \
                               as your password.";

    /// The Human, if the key is their own. Else they say who they are.
    pub fn you(&self) -> Option<&PlanePerson> {
        self.is_own_account.then_some(&self.account)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaneProject {
    pub id: PlaneId,
    pub key: String,
    pub name: String,
    /// The account can write there. If not, it is only a guest or no member.
    pub writes: bool,
    /// An agent works in it. The key should open no others.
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
