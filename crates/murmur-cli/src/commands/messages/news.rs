//! Entries that are new in 0.4.0, in one line each.

use murmur_proto::{Author, Change, Event, Item, Talk, TeamPatch, UpdateAnswer};

use super::{Names, short};
use crate::text::clean;

pub(super) fn summary(names: &Names, item: &Item) -> String {
    let who = &item.machine;
    let author = |by: &Author| match by {
        Author::Human | Author::Somebody => who.to_string(),
        Author::Agent(agent) => format!("{agent}@{who}"),
    };
    match &item.event {
        Event::TeamSet { team, by, patch } => {
            let patch = patch.read().unwrap_or_default();
            format!("{} {}", author(by), team_change(team.as_str(), &patch))
        }
        Event::AgentRenamed { from, to, .. } => format!("{from}@{who} is now {to}@{who}"),
        Event::AgentNamed {
            machine,
            agent,
            name,
        } => {
            let agent = format!("{agent}@{}", names.get(*machine));
            match name {
                Some(name) => format!("{who} asked to call {agent} {name}"),
                None => format!("{who} asked to call {agent} as its Claude is called"),
            }
        }
        Event::ChangeAsked { by, change, .. } => {
            let what = change.read().ok();
            let what = what.map_or("something that a newer murmur knows", |c| wish(&c));
            format!("{} asks to change {what}", author(by))
        }
        Event::ChangeAnswered { request, allow, .. } => {
            let verb = if *allow { "allowed" } else { "refused" };
            format!("{who} {verb} request {}", short(*request))
        }
        Event::Template { name, body } => match body {
            Some(_) => format!("{who} saved the template {name}"),
            None => format!("{who} deleted the template {name}"),
        },
        Event::RoomRenamed { name } => format!("{who} renamed the room to {name}"),
        Event::ConversationRemoved { with, removed } => {
            let with = match with {
                Talk::Agent(one) => format!("{}@{}", one.agent, names.get(one.machine)),
                Talk::Team(team) => format!("@{team}"),
            };
            let verb = if *removed { "removed" } else { "put back" };
            format!("{who} {verb} the conversation with {with}")
        }
        Event::UpdateAnswered { version, answer } => match answer {
            UpdateAnswer::Later => format!("{who} put off the update to {}", clean(version)),
            UpdateAnswer::Skip => format!("{who} skipped version {}", clean(version)),
        },
        Event::Task(_) => format!("{who} changed a task"),
        Event::Later { since, .. } => {
            format!("{who} wrote something for murmur {}", clean(since))
        }
        // `messages` names those that come here.
        _ => String::new(),
    }
}

fn team_change(team: &str, patch: &TeamPatch) -> String {
    match (&patch.name, patch.deleted) {
        (_, true) => format!("deleted @{team}"),
        (Some(name), _) => format!("renamed @{team} to @{name}"),
        (None, _) => format!("changed the settings of @{team}"),
    }
}

fn wish(change: &Change) -> &'static str {
    match change {
        Change::Approval { .. } => "an approval setting",
        Change::Lead { .. } | Change::StartLead { .. } => "who leads",
        Change::Member { .. } => "who is in a team",
        Change::Team { .. } => "a team",
        Change::Tasks { .. } | Change::Finisher { .. } | Change::LeadBegins { .. } => {
            "how a team works on tasks"
        }
        Change::Project { .. } => "the projects of a team",
        Change::Plane { .. } | Change::You { .. } => "the connection to Plane",
        Change::MoveAgent { .. } => "the room of an agent",
        Change::RenameRoom { .. } => "the name of the room",
        Change::Leave { .. } => "which machines are in the room",
    }
}
