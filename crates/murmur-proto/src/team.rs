//! What a team is for, who does what in it, and its limits.

use murmur_core::{Address, Label, MachineId, NameError, Named, Policy, known_name};
use serde::{Deserialize, Serialize};

use crate::{PlaneId, Refused};

pub const MAX_TEAMS: usize = 64;
pub const MAX_MEMBERS: usize = 50;
/// In a room, for all teams together.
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

/// In which language a team writes its tasks.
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

/// What an agent does with the tasks of a team. A member without any gets none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TeamRole {
    Worker,
    Reviewer,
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

/// The free fields of a team. Only what is there changes. Fields that this
/// version does not know have no effect, since none of these loosens anything.
/// `A` is an [`AgentRef`] in entries and an [`Address`] in requests.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(bound(deserialize = "A: Deserialize<'de>"))]
pub struct TeamPatch<A = AgentRef> {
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
    pub roles: Vec<MemberRoles<A>>,
    /// Its new name. Everything follows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<Label>,
    /// Ends the team with all of its settings. Nothing else counts then.
    #[serde(default, skip_serializing_if = "is_false")]
    pub deleted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemberRoles<A = AgentRef> {
    pub agent: A,
    pub roles: Vec<TeamRole>,
}

pub(crate) fn is_false(value: &bool) -> bool {
    !value
}

impl<A> Default for TeamPatch<A> {
    fn default() -> Self {
        Self {
            purpose: None,
            done: None,
            rules: None,
            language: None,
            roles: Vec::new(),
            name: None,
            deleted: false,
        }
    }
}

impl<A> TeamPatch<A> {
    /// Whether every text fits. Whether a new name is free depends on the room.
    pub fn check(&self) -> Result<(), Refused> {
        let texts = [
            ("purpose", &self.purpose, MAX_PURPOSE),
            ("done", &self.done, MAX_DONE),
            ("rules", &self.rules, MAX_RULES),
        ];
        for (field, text, most) in texts {
            let count = text.as_ref().map_or(0, |text| text.chars().count());
            if count > most {
                return Err(Refused::TeamText { field, count, most });
            }
        }
        Ok(())
    }

    /// The same patch with agents named in another way. Fails with the first one
    /// that has no other name.
    pub fn map<B, E>(self, mut agent: impl FnMut(A) -> Result<B, E>) -> Result<TeamPatch<B>, E> {
        let roles = self.roles.into_iter().map(|one| {
            Ok(MemberRoles {
                agent: agent(one.agent)?,
                roles: one.roles,
            })
        });
        Ok(TeamPatch {
            roles: roles.collect::<Result<_, E>>()?,
            purpose: self.purpose,
            done: self.done,
            rules: self.rules,
            language: self.language,
            name: self.name,
            deleted: self.deleted,
        })
    }
}

/// A team's name, as somebody typed it. The engine checks those of new ones again.
pub fn team_name(typed: &str) -> Result<Label, NameError> {
    known_name(Named::Team, typed)
}

/// All about a team, for display. `Status::teams` has it for each one, if the
/// daemon is new enough.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TeamSettings {
    pub purpose: Written,
    pub done: Written,
    pub rules: Written,
    pub language: Language,
    /// Between its members. `None` if each agent's own setting counts.
    pub approval: Option<Policy>,
    /// In the order of `TeamInfo::members`.
    pub members: Vec<MemberInfo>,
    pub tasks: bool,
    pub projects: Vec<ProjectInfo>,
    pub finisher: Finisher,
    /// The lead may begin tasks that somebody else than the Human wrote.
    pub lead_begins: bool,
}

/// A text of a team, and who wrote it.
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
pub struct MemberInfo {
    pub agent: Address,
    pub roles: Vec<TeamRole>,
    /// As a member of this team.
    #[serde(default)]
    pub approval: Option<Policy>,
    /// Whether the team's approval settings count for it. If not, that waits for
    /// a yes of the Human.
    #[serde(default)]
    pub counts: bool,
}

/// A project of Plane that a team works in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectInfo {
    pub id: PlaneId,
    /// Such as SHOP.
    pub key: String,
    pub name: String,
    /// The state that stands for Review. `None` if a label does.
    #[serde(default)]
    pub review: Option<String>,
    /// Tasks that are neither done nor cancelled.
    #[serde(default)]
    pub open: usize,
}
