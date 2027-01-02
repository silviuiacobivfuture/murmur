//! How version 1 writes things, and how they are read. A field that must be there
//! and is not makes the whole answer unusable; nothing is guessed.

use serde::Deserialize;

use crate::{
    Comment, Cycle, Date, EstimatePoint, External, Id, Label, Member, Module, Moment, Priority,
    Project, Relation, RelationKind, RichText, Role, State, StateGroup, User, WorkItem,
    text::{NAME, line},
};

/// Plane can also tell a binary copy of each description, which is large.
pub(super) const ITEM: &str = "id,project,sequence_id,name,description_html,state,priority,\
    assignees,labels,parent,start_date,target_date,estimate_point,external_source,external_id,archived_at,\
    created_by,updated_by,created_at,updated_at,completed_at";
pub(super) const COMMENT: &str =
    "id,issue,comment_html,actor,external_source,external_id,created_at,updated_at";
pub(super) const PROJECT: &str = "id,name,identifier,description,is_member,member_role,network,archived_at,module_view,cycle_view,estimate";

fn name(text: &str) -> String {
    line(text, NAME)
}

fn long(text: Option<String>) -> String {
    line(&text.unwrap_or_default(), 4000)
}

fn external(source: Option<String>, id: Option<String>) -> Option<External> {
    let (source, id) = source.zip(id)?;
    (!source.is_empty() && !id.is_empty()).then_some(External { source, id })
}

#[derive(Deserialize)]
pub(super) struct WireUser {
    id: Id,
    #[serde(default)]
    first_name: String,
    #[serde(default)]
    last_name: String,
    #[serde(default)]
    display_name: String,
    email: Option<String>,
}

impl From<WireUser> for User {
    fn from(wire: WireUser) -> Self {
        let mut shown = name(&wire.display_name);
        if shown.is_empty() {
            shown = name(&format!("{} {}", wire.first_name, wire.last_name));
        }
        Self {
            id: wire.id,
            name: shown,
            email: wire
                .email
                .map(|email| name(&email))
                .filter(|e| !e.is_empty()),
        }
    }
}

#[derive(Deserialize)]
pub(super) struct WireMember {
    #[serde(flatten)]
    user: WireUser,
    role: u16,
    is_active: bool,
    #[serde(default)]
    is_bot: bool,
}

pub(super) fn role_number(role: Role) -> u16 {
    match role {
        Role::Guest => 5,
        Role::Member => 15,
        Role::Admin => 20,
    }
}

fn role(number: u16) -> Role {
    match number {
        20.. => Role::Admin,
        15..20 => Role::Member,
        _ => Role::Guest,
    }
}

impl From<WireMember> for Member {
    fn from(wire: WireMember) -> Self {
        Self {
            user: wire.user.into(),
            role: role(wire.role),
            is_active: wire.is_active,
            is_bot: wire.is_bot,
        }
    }
}

#[derive(Deserialize)]
pub(super) struct WireProject {
    id: Id,
    name: String,
    identifier: String,
    description: Option<String>,
    is_member: Option<bool>,
    member_role: Option<u16>,
    network: Option<u16>,
    archived_at: Option<String>,
    #[serde(default)]
    module_view: bool,
    #[serde(default)]
    cycle_view: bool,
    #[serde(default)]
    estimate: Option<Id>,
}

impl From<WireProject> for Project {
    fn from(wire: WireProject) -> Self {
        Self {
            id: wire.id,
            name: name(&wire.name),
            key: name(&wire.identifier),
            description: long(wire.description),
            is_member: wire.is_member.unwrap_or_default(),
            role: wire.member_role.map(role),
            is_public: wire.network == Some(2),
            is_archived: wire.archived_at.is_some(),
            has_modules: wire.module_view,
            has_cycles: wire.cycle_view,
            estimate: wire.estimate,
        }
    }
}

#[derive(Deserialize)]
pub(super) struct WireState {
    id: Id,
    name: String,
    group: StateGroup,
    #[serde(default)]
    default: bool,
    #[serde(default)]
    sequence: f64,
}

impl From<WireState> for State {
    fn from(wire: WireState) -> Self {
        Self {
            id: wire.id,
            name: name(&wire.name),
            group: wire.group,
            is_default: wire.default,
            order: wire.sequence,
        }
    }
}

#[derive(Deserialize)]
pub(super) struct WireLabel {
    id: Id,
    name: String,
    color: Option<String>,
}

impl From<WireLabel> for Label {
    fn from(wire: WireLabel) -> Self {
        Self {
            id: wire.id,
            name: name(&wire.name),
            color: line(&wire.color.unwrap_or_default(), 50),
        }
    }
}

#[derive(Deserialize)]
pub(super) struct WireModule {
    id: Id,
    name: String,
    description: Option<String>,
    status: Option<String>,
    lead: Option<Id>,
    start_date: Option<Date>,
    target_date: Option<Date>,
    #[serde(default)]
    external_source: Option<String>,
    #[serde(default)]
    external_id: Option<String>,
}

impl From<WireModule> for Module {
    fn from(wire: WireModule) -> Self {
        Self {
            id: wire.id,
            name: name(&wire.name),
            description: long(wire.description),
            status: line(&wire.status.unwrap_or_default(), 50),
            lead: wire.lead,
            start: wire.start_date,
            target: wire.target_date,
            external: external(wire.external_source, wire.external_id),
        }
    }
}

#[derive(Deserialize)]
pub(super) struct WirePoint {
    id: Id,
    #[serde(default)]
    key: i64,
    value: String,
}

impl From<WirePoint> for EstimatePoint {
    fn from(wire: WirePoint) -> Self {
        Self {
            id: wire.id,
            order: wire.key,
            value: line(&wire.value, 20),
        }
    }
}

#[derive(Deserialize)]
pub(super) struct WireCycle {
    id: Id,
    name: String,
    description: Option<String>,
    start_date: Option<Moment>,
    end_date: Option<Moment>,
}

impl From<WireCycle> for Cycle {
    fn from(wire: WireCycle) -> Self {
        Self {
            id: wire.id,
            name: name(&wire.name),
            description: long(wire.description),
            start: wire.start_date,
            end: wire.end_date,
        }
    }
}

#[derive(Deserialize)]
pub(super) struct WireItem {
    id: Id,
    project: Id,
    sequence_id: u64,
    name: String,
    description_html: Option<String>,
    state: Option<Id>,
    #[serde(default)]
    priority: Priority,
    assignees: Vec<Id>,
    labels: Vec<Id>,
    parent: Option<Id>,
    start_date: Option<Date>,
    target_date: Option<Date>,
    #[serde(default)]
    estimate_point: Option<Id>,
    external_source: Option<String>,
    external_id: Option<String>,
    archived_at: Option<String>,
    created_by: Option<Id>,
    #[serde(default)]
    updated_by: Option<Id>,
    created_at: Moment,
    updated_at: Moment,
    completed_at: Option<Moment>,
}

impl From<WireItem> for WorkItem {
    fn from(wire: WireItem) -> Self {
        Self {
            id: wire.id,
            project: wire.project,
            number: wire.sequence_id,
            title: name(&wire.name),
            description: RichText::new(wire.description_html.unwrap_or_default()),
            state: wire.state,
            priority: wire.priority,
            assignees: wire.assignees,
            labels: wire.labels,
            parent: wire.parent,
            start: wire.start_date,
            target: wire.target_date,
            estimate: wire.estimate_point,
            external: external(wire.external_source, wire.external_id),
            is_archived: wire.archived_at.is_some(),
            created_by: wire.created_by,
            updated_by: wire.updated_by,
            created: wire.created_at,
            updated: wire.updated_at,
            completed: wire.completed_at,
        }
    }
}

#[derive(Deserialize)]
pub(super) struct WireComment {
    id: Id,
    issue: Id,
    comment_html: Option<String>,
    actor: Option<Id>,
    external_source: Option<String>,
    external_id: Option<String>,
    created_at: Moment,
    updated_at: Moment,
}

impl From<WireComment> for Comment {
    fn from(wire: WireComment) -> Self {
        Self {
            id: wire.id,
            item: wire.issue,
            text: RichText::new(wire.comment_html.unwrap_or_default()),
            author: wire.actor,
            external: external(wire.external_source, wire.external_id),
            created: wire.created_at,
            updated: wire.updated_at,
        }
    }
}

/// The other end of a relation.
#[derive(Deserialize)]
struct WireEnd {
    project_id: Id,
    issue_id: Id,
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub(super) struct WireRelations {
    blocking: Vec<WireEnd>,
    blocked_by: Vec<WireEnd>,
    duplicate: Vec<WireEnd>,
    relates_to: Vec<WireEnd>,
    start_before: Vec<WireEnd>,
    start_after: Vec<WireEnd>,
    finish_before: Vec<WireEnd>,
    finish_after: Vec<WireEnd>,
}

impl From<WireRelations> for Vec<Relation> {
    fn from(wire: WireRelations) -> Self {
        [
            (RelationKind::Blocking, wire.blocking),
            (RelationKind::BlockedBy, wire.blocked_by),
            (RelationKind::Duplicate, wire.duplicate),
            (RelationKind::RelatesTo, wire.relates_to),
            (RelationKind::StartBefore, wire.start_before),
            (RelationKind::StartAfter, wire.start_after),
            (RelationKind::FinishBefore, wire.finish_before),
            (RelationKind::FinishAfter, wire.finish_after),
        ]
        .into_iter()
        .flat_map(|(kind, ends)| {
            ends.into_iter().map(move |end| Relation {
                kind,
                item: end.issue_id,
                project: end.project_id,
            })
        })
        .collect()
    }
}
