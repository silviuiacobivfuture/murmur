//! Templates for rooms: texts and roles. A template can only wish for settings
//! that need the Human, and it names no agent, machine, project or key.

use murmur_core::{Label, Policy, is_hidden, quote};
use serde::{Deserialize, Serialize};

use crate::{AgentRef, Refused, RoomPatch, WorkRole, room::is_false};

pub const MAX_TEMPLATES: usize = 30;
/// Of the file, in bytes.
pub const MAX_TEMPLATE: usize = 16 * 1024;
const VERSION: u16 = 1;
/// Of what it is about, and of a hint, in characters.
const MAX_LINE: usize = 300;
/// Agents with one role.
const MAX_PLACES: u8 = 50;

/// What every version can read of a file.
#[derive(Deserialize)]
struct Form {
    murmur_template: Option<u16>,
}

fn refuse<T>(problem: impl Into<String>) -> Result<T, Refused> {
    Err(Refused::Template(problem.into()))
}

fn too_large<T>() -> Result<T, Refused> {
    refuse(format!("it is larger than {} KB", MAX_TEMPLATE / 1024))
}

/// The error can repeat what is in the file, at any length.
fn shown(error: &serde_json::Error) -> String {
    quote::line(&error.to_string(), 200)
}

fn check_version(version: Option<u16>) -> Result<(), Refused> {
    match version {
        Some(VERSION) => Ok(()),
        Some(version) if version > VERSION => refuse("it was made for a later version of murmur"),
        _ => refuse("\"murmur_template\" is not 1, so it is no template"),
    }
}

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
    /// The Human saved it, so its texts are their words in a room that they use it
    /// for. The daemon says so, whatever a file claims.
    #[serde(default, skip_serializing_if = "is_false")]
    pub by_human: bool,
}

/// So many agents with this role are of use.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Place {
    pub role: WorkRole,
    pub count: u8,
    #[serde(default)]
    pub hint: String,
}

impl Place {
    /// For example "2 workers".
    pub fn words(&self) -> String {
        let role = match self.role {
            WorkRole::Worker => "worker",
            WorkRole::Reviewer => "reviewer",
        };
        let many = if self.count == 1 { "" } else { "s" };
        format!("{} {role}{many}", self.count)
    }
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
    /// The texts and roles that the room has now.
    Room { name: Label, about: String },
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
    /// Reads and checks a file, whoever made it.
    pub fn read(json: &str) -> Result<Self, Refused> {
        if json.len() > MAX_TEMPLATE {
            return too_large();
        }
        // Editors on Windows put this in front.
        let json = json.trim_start_matches('\u{feff}');
        // A list with the bare values would be read too, and nobody could check that.
        if !json.trim_start().starts_with('{') {
            return refuse("it is no JSON file with the fields of a template");
        }
        let form: Form = match serde_json::from_str(json) {
            Ok(form) => form,
            Err(error) => return refuse(shown(&error)),
        };
        // Before its fields, since a later version may have others.
        check_version(form.murmur_template)?;
        let template: Self = match serde_json::from_str(json) {
            Ok(template) => template,
            Err(error) => return refuse(shown(&error)),
        };
        template.check()?;
        Ok(template)
    }

    /// The same from what is in the file, which can be anything.
    pub fn from_file(bytes: &[u8]) -> Result<Self, Refused> {
        // Before its text, which may be cut within a character.
        if bytes.len() > MAX_TEMPLATE {
            return too_large();
        }
        match std::str::from_utf8(bytes) {
            Ok(text) => Self::read(text),
            Err(_) => refuse("it is not a text file in UTF-8"),
        }
    }

    /// The text of the file to give away.
    pub fn to_file(&self) -> Result<String, serde_json::Error> {
        let shared = Self {
            // True only here.
            by_human: false,
            ..self.clone()
        };
        serde_json::to_string_pretty(&shared).map(|text| text + "\n")
    }

    /// Everything that is in it, under titles, since agents would read it as the rules
    /// of their room. The name is not in it. The lines are as the file has them.
    pub fn parts(&self) -> Vec<(&'static str, Vec<String>)> {
        let lines = |text: &str| text.lines().map(String::from).collect::<Vec<_>>();
        let places = self.roles.iter();
        let places = places.map(|place| format!("{}. {}", place.words(), place.hint));
        let mut wishes = Vec::new();
        if let Some(policy) = self.wishes.approval {
            let policy = match policy {
                Policy::Ask => "ask",
                Policy::Auto => "auto",
                Policy::Inbox => "inbox",
                Policy::Block => "block",
            };
            wishes.push(format!("Messages between all agents: {policy}"));
        }
        if self.wishes.tasks {
            wishes.push("Tasks".into());
        }
        let parts = [
            ("About", lines(&self.about)),
            ("Purpose", lines(&self.purpose)),
            ("Done means", lines(&self.done)),
            ("Rules", lines(&self.rules)),
            ("Made for", places.collect()),
            ("Asks the Human for", wishes),
        ];
        let is_said = |line: &String| !line.trim().is_empty();
        let parts = parts.into_iter();
        parts
            .map(|(title, lines)| (title, lines.into_iter().filter(is_said).collect()))
            .filter(|(_, lines): &(_, Vec<String>)| !lines.is_empty())
            .collect()
    }

    pub fn check(&self) -> Result<(), Refused> {
        check_version(Some(self.murmur_template))?;
        self.patch::<AgentRef>().check()?;
        let hints = self.roles.iter().map(|place| ("hint", &place.hint));
        for (field, text) in hints.chain([("about", &self.about)]) {
            let count = text.chars().count();
            if count > MAX_LINE {
                return refuse(format!(
                    "\"{field}\" has {count} characters, and {MAX_LINE} are allowed"
                ));
            }
        }
        let texts = [&self.about, &self.purpose, &self.done, &self.rules];
        let hints = self.roles.iter().map(|place| &place.hint);
        let is_unseen = |c: char| is_hidden(c) || (c.is_control() && !matches!(c, '\n' | '\t'));
        if texts
            .into_iter()
            .chain(hints)
            .any(|text| text.contains(is_unseen))
        {
            return refuse("it has characters that nobody can see, which could hide something");
        }
        for (index, place) in self.roles.iter().enumerate() {
            if place.count == 0 || place.count > MAX_PLACES {
                return refuse(format!(
                    "a room can have 1 to {MAX_PLACES} agents with a role"
                ));
            }
            if self.roles[..index]
                .iter()
                .any(|other| other.role == place.role)
            {
                return refuse("it names a role twice");
            }
        }
        Ok(())
    }

    /// What a room gets from it. The wishes are apart.
    pub fn patch<A>(&self) -> RoomPatch<A> {
        RoomPatch {
            purpose: Some(self.purpose.clone()),
            done: Some(self.done.clone()),
            rules: Some(self.rules.clone()),
            ..RoomPatch::default()
        }
    }
}
