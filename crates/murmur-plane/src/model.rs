//! What Plane has, independent of the version of its API. Names and texts were
//! written by people: they are shortened and cleaned, but still not to be trusted.

use serde::{Deserialize, Serialize};

use crate::{Date, Id, Moment, RichText};

/// What answers at the address.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Server {
    pub api: Api,
    /// Such as `PLANE_COMMUNITY`, if the server tells it.
    pub edition: Option<String>,
    /// Such as `1.4.1`, if the server tells it.
    pub version: Option<String>,
    /// Whom the key belongs to.
    pub me: User,
}

/// The version of the API that is used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Api {
    V1,
}

/// A person or a bot with an account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct User {
    pub id: Id,
    /// The name that Plane shows.
    pub name: String,
    pub email: Option<String>,
}

/// What somebody may do in a workspace or a project. More comes later in the order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    /// Looks and comments. A guest cannot get work items.
    Guest,
    Member,
    Admin,
}

/// Somebody in a workspace or a project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Member {
    pub user: User,
    pub role: Role,
    /// Whoever was removed stays in the list, inactive.
    pub is_active: bool,
    pub is_bot: bool,
}

impl Member {
    /// Whether work items of the project can be given to them.
    pub fn is_assignable(&self) -> bool {
        self.is_active && self.role >= Role::Member
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Project {
    pub id: Id,
    pub name: String,
    /// The start of the names of its work items, such as `WEB` in `WEB-12`.
    pub key: String,
    pub description: String,
    /// Whether the owner of the key is a member. Public projects are listed for
    /// everybody, but only members see what is in them.
    pub is_member: bool,
    /// What they may do in it, if they are a member and the server tells it.
    pub role: Option<Role>,
    /// Whether everybody in the workspace sees that it exists, and can join it.
    pub is_public: bool,
    pub is_archived: bool,
    pub has_modules: bool,
    pub has_cycles: bool,
    /// The scale for the size of work items, if the project uses one.
    pub estimate: Option<Id>,
}

/// What a state means. Every project names its states itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StateGroup {
    Backlog,
    Unstarted,
    Started,
    Completed,
    Cancelled,
    /// One that this version of murmur does not know.
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct State {
    pub id: Id,
    pub name: String,
    pub group: StateGroup,
    /// Work items get it if no other is chosen.
    pub is_default: bool,
    /// The place among the states of the project.
    pub order: f64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Label {
    pub id: Id,
    pub name: String,
    pub color: String,
}

/// A part of a project with its own work items.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Module {
    pub id: Id,
    pub name: String,
    pub description: String,
    /// Such as `in-progress`, as Plane writes it.
    pub status: String,
    pub lead: Option<Id>,
    pub start: Option<Date>,
    pub target: Option<Date>,
    pub external: Option<External>,
}

impl Module {
    /// The words that Plane has for where a module is.
    pub const PLANNED: &str = "planned";
    pub const IN_PROGRESS: &str = "in-progress";
    pub const COMPLETED: &str = "completed";
    pub const CANCELLED: &str = "cancelled";
}

/// One step of the scale that a project has for the size of its work items.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EstimatePoint {
    pub id: Id,
    /// The place in the scale, the smallest first.
    pub order: i64,
    /// What people see, such as `5` or `XL`.
    pub value: String,
}

/// A time in which chosen work items are to be done.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cycle {
    pub id: Id,
    pub name: String,
    pub description: String,
    pub start: Option<Moment>,
    pub end: Option<Moment>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Priority {
    Urgent,
    High,
    Medium,
    Low,
    /// None was chosen, or one that this version of murmur does not know.
    #[default]
    #[serde(other)]
    None,
}

/// The ID that something has in another program. Plane finds it again by it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct External {
    /// The program, such as `murmur`.
    pub source: String,
    /// Unique among everything of that program in the project.
    pub id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkItem {
    pub id: Id,
    pub project: Id,
    /// The number in `WEB-12`. It is never used again.
    pub number: u64,
    pub title: String,
    pub description: RichText,
    pub state: Option<Id>,
    pub priority: Priority,
    pub assignees: Vec<Id>,
    pub labels: Vec<Id>,
    pub parent: Option<Id>,
    pub start: Option<Date>,
    pub target: Option<Date>,
    /// A step of the scale of its project.
    pub estimate: Option<Id>,
    pub external: Option<External>,
    pub is_archived: bool,
    pub created_by: Option<Id>,
    /// Who changed anything of it last.
    pub updated_by: Option<Id>,
    pub created: Moment,
    /// Also moves when somebody comments, relates it to another or takes it out of
    /// a module. It does not when it is put into one, nor when a label that it has
    /// is renamed or deleted (seen with 1.4.1).
    pub updated: Moment,
    pub completed: Option<Moment>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Comment {
    pub id: Id,
    pub item: Id,
    pub text: RichText,
    /// Whoever wrote it.
    pub author: Option<Id>,
    pub external: Option<External>,
    pub created: Moment,
    pub updated: Moment,
}

/// One step in the history that Plane keeps of a work item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Activity {
    /// If somebody changes the description several times with nothing between, Plane
    /// keeps the first value, and moves this to the last change.
    pub at: Moment,
    /// Such as [`Activity::TITLE`]. Empty for its creation.
    pub field: String,
    pub value: String,
    pub by: Option<Id>,
}

impl Activity {
    pub const TITLE: &str = "name";
    pub const TEXT: &str = "description";

    pub fn is_text(&self) -> bool {
        matches!(self.field.as_str(), Self::TITLE | Self::TEXT)
    }
}

/// The newest steps first. Plane writes them a moment after the change itself.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct History {
    pub acts: Vec<Activity>,
    /// There are no older ones.
    pub is_whole: bool,
}

/// How a work item stands to another one, read from the first to the second.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RelationKind {
    Blocking,
    BlockedBy,
    Duplicate,
    RelatesTo,
    StartBefore,
    StartAfter,
    FinishBefore,
    FinishAfter,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Relation {
    pub kind: RelationKind,
    /// The other work item. It can be in another project.
    pub item: Id,
    pub project: Id,
}
