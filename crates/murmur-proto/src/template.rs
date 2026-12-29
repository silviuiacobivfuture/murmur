//! Templates for teams: texts and roles. A template can only wish for settings
//! that need the Human, and it names no agent, machine, project or key.

use murmur_core::{Label, Policy};
use serde::{Deserialize, Serialize};

use crate::{AgentRef, Refused, TeamPatch, TeamRole};

pub const MAX_TEMPLATES: usize = 30;
/// Of the file, in bytes.
pub const MAX_TEMPLATE: usize = 16 * 1024;
const VERSION: u16 = 1;

/// The file, and what is kept. A field that is not known is refused.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Template {
    /// The form of the file, which is 1.
    pub murmur_template: u16,
    pub name: Label,
    #[serde(default)]
    pub about: String,
    #[serde(default)]
    pub purpose: String,
    #[serde(default)]
    pub done: String,
    #[serde(default)]
    pub rules: String,
    #[serde(default)]
    pub roles: Vec<Place>,
    #[serde(default)]
    pub wishes: Wishes,
}

/// So many members with this role are of use.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Place {
    pub role: TeamRole,
    pub count: u8,
    #[serde(default)]
    pub hint: String,
}

/// Becomes a normal request for a change, and no setting.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wishes {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approval: Option<Policy>,
    #[serde(default)]
    pub tasks: bool,
}

/// Where a template that is saved comes from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TemplateFrom {
    /// The texts and roles that a team has now.
    Team {
        team: Label,
        name: Label,
        about: String,
    },
    /// From a file that the Human has seen.
    File(Template),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TemplateInfo {
    pub template: Template,
    /// Comes with murmur and cannot be deleted.
    pub built_in: bool,
}

impl Template {
    /// Reads and checks a file.
    pub fn read(json: &str) -> Result<Self, Refused> {
        if json.len() > MAX_TEMPLATE {
            return Err(Refused::Template(format!(
                "it is larger than {} KB",
                MAX_TEMPLATE / 1024
            )));
        }
        let read: Result<Self, _> = serde_json::from_str(json);
        let template = read.map_err(|error| Refused::Template(error.to_string()))?;
        template.check()?;
        Ok(template)
    }

    pub fn check(&self) -> Result<(), Refused> {
        if self.murmur_template != VERSION {
            return Err(Refused::Template(
                "it was made for a later version of murmur".into(),
            ));
        }
        self.patch::<AgentRef>().check()
    }

    /// What a new team gets from it. The wishes are apart.
    pub fn patch<A>(&self) -> TeamPatch<A> {
        TeamPatch {
            purpose: Some(self.purpose.clone()),
            done: Some(self.done.clone()),
            rules: Some(self.rules.clone()),
            ..TeamPatch::default()
        }
    }
}
