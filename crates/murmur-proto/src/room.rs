//! What a room is for, what each of its agents does, and the limits of both.

use murmur_core::{
    Address, EVERYBODY, Label, Line, MachineId, Policy, PolicySource, Resolved, Verdict,
};
use serde::{Deserialize, Serialize};

use crate::{Level, LimitRow, NamedRule, PlaneId, PlanePart, ProjectPace, Refused, TaskState};

/// That the agents of a room have, all together.
pub const MAX_PROJECTS: usize = 10;
/// In characters.
pub const MAX_PURPOSE: usize = 500;
pub const MAX_DONE: usize = 1_000;
pub const MAX_RULES: usize = 4_000;

/// An agent as entries name it. The machine keeps its ID, whatever it is called.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentRef {
    pub machine: MachineId,
    pub agent: Label,
}

/// Who did something, on the machine that wrote the entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Author {
    /// Over a connection that showed the PIN, or the page.
    Human,
    /// Without having shown that, so perhaps a program. Screens name the machine.
    Somebody,
    Agent(Label),
}

/// In which language the tasks of a room are written.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Language {
    #[default]
    #[serde(rename = "en")]
    English,
    #[serde(rename = "ro")]
    Romanian,
    #[serde(rename = "de")]
    German,
    #[serde(rename = "fr")]
    French,
    #[serde(rename = "es")]
    Spanish,
    #[serde(rename = "it")]
    Italian,
}

impl Language {
    pub const ALL: [Self; 6] = [
        Self::Romanian,
        Self::English,
        Self::German,
        Self::French,
        Self::Spanish,
        Self::Italian,
    ];

    /// As commands and files write it.
    pub fn code(self) -> &'static str {
        match self {
            Self::English => "en",
            Self::Romanian => "ro",
            Self::German => "de",
            Self::French => "fr",
            Self::Spanish => "es",
            Self::Italian => "it",
        }
    }

    /// Its own name for itself.
    pub fn name(self) -> &'static str {
        match self {
            Self::English => "English",
            Self::Romanian => "Română",
            Self::German => "Deutsch",
            Self::French => "Français",
            Self::Spanish => "Español",
            Self::Italian => "Italiano",
        }
    }
}

/// What an agent does with the tasks of its project. Without any it gets none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkRole {
    Worker,
    Reviewer,
}

impl WorkRole {
    pub const ALL: [Self; 2] = [Self::Worker, Self::Reviewer];

    pub fn word(self) -> &'static str {
        match self {
            Self::Worker => "worker",
            Self::Reviewer => "reviewer",
        }
    }
}

/// Who finishes a task that was reviewed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Finisher {
    /// Without a reviewer the lead, if it did not do the work itself.
    #[default]
    Reviewer,
    Human,
}

/// The free fields of a room. Only what is there changes. Fields that this version
/// does not know have no effect, since none of these loosens anything. `A` is an
/// [`AgentRef`] in entries and an [`Address`] in requests.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(bound(deserialize = "A: Deserialize<'de>"))]
pub struct RoomPatch<A = AgentRef> {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub purpose: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub done: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rules: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<Language>,
    /// `ContextInfo::version` of the rules that the writer saw. In a request: if those
    /// are not the rules any more, nothing changes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub over: Option<String>,
    /// Who proposed the rules, if the Human accepted a proposal. Nothing in a request.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    /// All roles of these agents from now on.
    #[serde(default = "Vec::new", skip_serializing_if = "Vec::is_empty")]
    pub roles: Vec<AgentRoles<A>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentRoles<A = AgentRef> {
    pub agent: A,
    pub roles: Vec<WorkRole>,
}

impl<A> Default for RoomPatch<A> {
    fn default() -> Self {
        Self {
            purpose: None,
            done: None,
            rules: None,
            language: None,
            over: None,
            from: None,
            roles: Vec::new(),
        }
    }
}

impl<A> RoomPatch<A> {
    /// Whether every text fits.
    pub fn check(&self) -> Result<(), Refused> {
        let texts = [
            ("purpose", &self.purpose, MAX_PURPOSE),
            ("done", &self.done, MAX_DONE),
            ("rules", &self.rules, MAX_RULES),
        ];
        for (field, text, most) in texts {
            let count = text.as_ref().map_or(0, |text| text.chars().count());
            if count > most {
                return Err(Refused::RoomText { field, count, most });
            }
        }
        Ok(())
    }

    /// The same patch with agents named in another way. Fails with the first one
    /// that has no other name.
    pub fn map<B, E>(self, mut agent: impl FnMut(A) -> Result<B, E>) -> Result<RoomPatch<B>, E> {
        let roles = self.roles.into_iter().map(|one| {
            Ok(AgentRoles {
                agent: agent(one.agent)?,
                roles: one.roles,
            })
        });
        Ok(RoomPatch {
            roles: roles.collect::<Result<_, E>>()?,
            purpose: self.purpose,
            done: self.done,
            rules: self.rules,
            language: self.language,
            over: self.over,
            from: self.from,
        })
    }
}

/// A project of Plane that an agent works in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectRef {
    pub id: PlaneId,
    /// Such as SHOP. For display, by whoever asks.
    pub key: String,
    /// Which state is Review. `None` marks it with a label.
    pub review: Option<PlaneId>,
}

/// All about how a room works, for display.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RoomSettings {
    pub purpose: Written,
    pub done: Written,
    pub rules: Written,
    pub language: Language,
    /// Between its agents. `None` if each agent's own setting counts.
    pub approval: Option<Policy>,
    /// Every agent of the room that counts here, by address.
    pub agents: Vec<Work>,
    pub tasks: bool,
    /// Those that its agents have.
    pub projects: Vec<ProjectInfo>,
    pub finisher: Finisher,
    /// The lead may begin tasks that somebody else than the Human wrote.
    pub lead_begins: bool,
    /// What it still needs before work can be handed out.
    pub lacks: Vec<Lack>,
    /// When agents write and when they test, for each project with checks.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub paces: Vec<ProjectPace>,
    /// What the Human limits, where something is set.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub limits: Vec<LimitRow>,
    /// Approval settings that end by themselves, the next one first.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub timed: Vec<NamedRule>,
}

/// The name of the group of a project: its key, as names are written.
pub fn group_of(key: &str) -> String {
    key.to_ascii_lowercase()
}

fn verdict(policy: Policy, because: Line) -> Verdict {
    Verdict { policy, because }
}

impl RoomSettings {
    /// When agents write and test in a project. `None` where nothing is checked.
    pub fn pace_of(&self, project: &str) -> Option<&ProjectPace> {
        self.paces.iter().find(|pace| pace.project == project)
    }

    /// What counts for messages of other agents of the room to this one, by the rule of
    /// [`murmur_core::resolve`]. `own` is what the agent or its machine has.
    pub fn reach(&self, agent: &Address, own: Resolved) -> Verdict {
        let work = self.agents.iter().find(|one| one.agent == *agent);
        let room = self
            .approval
            .filter(|_| work.is_some_and(|work| work.counts));
        match (own.source, room) {
            (PolicySource::Agent, _) => verdict(own.policy, Line::Agent),
            (_, Some(policy)) => verdict(policy, Line::Room),
            (PolicySource::Machine, None) => verdict(own.policy, Line::Machine),
            (PolicySource::Default, None) => verdict(own.policy, Line::Default),
        }
    }

    /// Whether messages can go to this group, see `Recipient::Group`.
    pub fn has_group(&self, name: &Label) -> bool {
        name.as_str() == EVERYBODY
            || self
                .projects
                .iter()
                .any(|one| group_of(&one.key) == name.as_str())
    }
}

/// What a room is not ready without. Agents that are offline count as there.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Lack {
    Lead,
    Worker,
}

/// What an agent does in the room.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Work {
    pub agent: Address,
    pub roles: Vec<WorkRole>,
    /// The key of its project, such as SHOP.
    #[serde(default)]
    pub project: Option<String>,
    /// Whether the room's approval setting counts for it. If not, that waits for a
    /// yes of the Human.
    #[serde(default)]
    pub counts: bool,
}

/// A text of a room, and who wrote it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Written {
    pub text: String,
    /// `None` if nobody wrote it yet.
    pub by: Option<Author>,
    pub machine: Option<Label>,
    /// In Unix milliseconds.
    pub at: u64,
    /// What "Put back" writes.
    pub before: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectInfo {
    pub id: PlaneId,
    pub key: String,
    pub name: String,
    /// The state that stands for Review. `None` if a label does.
    #[serde(default)]
    pub review: Option<String>,
    /// Tasks that are neither done nor cancelled.
    #[serde(default)]
    pub open: usize,
    /// How strictly murmur checks the work in it. Left out if it is Light.
    #[serde(default, skip_serializing_if = "Level::is_default")]
    pub level: Level,
    /// The command that agents run before they finish a task of it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub program: Option<String>,
    /// The states that it has no place for in Plane.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub missing: Vec<TaskState>,
    /// What it has turned off in Plane, so murmur leaves it out.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub off: Vec<PlanePart>,
}

pub(crate) fn is_false(value: &bool) -> bool {
    !value
}
