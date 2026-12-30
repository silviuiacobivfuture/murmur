//! What versions before 0.5 wrote about teams. A room had several then, each with its
//! members, texts and settings. Logs still hold it, so it can be read, and the engine
//! turns it into settings of the room. Nothing here is ever written again, except by
//! tests that make such a log.

use murmur_core::{Label, Policy};
use serde::{Deserialize, Serialize};

use crate::{AgentRef, EntryId, Finisher, Language, PlaneId, WorkRole, room::is_false};

/// Whose approval setting, in a team.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum OldApprovalOf {
    Team(Label),
    Member { team: Label, agent: AgentRef },
}

/// A change of a team that the Human allowed or refused.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "change", rename_all = "snake_case", deny_unknown_fields)]
pub enum OldChange {
    Approval {
        of: OldApprovalOf,
        policy: Option<Policy>,
    },
    Member {
        team: Label,
        agent: AgentRef,
        member: bool,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        settings: Vec<EntryId>,
    },
    Team {
        team: Label,
        patch: TeamPatch,
    },
    Tasks {
        team: Label,
        on: bool,
    },
    Project {
        team: Label,
        project: PlaneId,
        key: String,
        on: bool,
        review: Option<PlaneId>,
    },
    Finisher {
        team: Label,
        finisher: Finisher,
    },
    LeadBegins {
        team: Label,
        allowed: bool,
    },
}

/// What was said about a team. Only what is there changed. Fields that this
/// version does not know have no effect, since none of these loosens anything.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TeamPatch {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub purpose: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub done: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rules: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<Language>,
    /// All roles of these members from now on.
    #[serde(default = "Vec::new", skip_serializing_if = "Vec::is_empty")]
    pub roles: Vec<MemberRoles>,
    /// Its new name. Everything follows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<Label>,
    /// Ends the team with all of its settings. Nothing else counts then.
    #[serde(default, skip_serializing_if = "is_false")]
    pub deleted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemberRoles {
    pub agent: AgentRef,
    pub roles: Vec<WorkRole>,
}
