//! Entries that are new in 0.4.0, in one line each.

use murmur_core::show_command;
use murmur_proto::{
    Author, Change, ContextEvent, Event, Item, Judged, RoomPatch, Talk, TaskAct, UpdateAnswer,
};

use super::{Names, short};
use crate::text::clean;

pub(super) fn summary(names: &Names, item: &Item) -> String {
    let who = &item.machine;
    let author = |by: &Author| match by {
        Author::Human | Author::Somebody => who.to_string(),
        Author::Agent(agent) => format!("{agent}@{who}"),
    };
    match &item.event {
        Event::RoomSet { by, patch } => {
            let patch = patch.read().unwrap_or_default();
            format!("{} {}", author(by), written(&patch))
        }
        // Until 0.4, agents could be in groups with names of their own.
        Event::TeamChanged { .. } | Event::TeamSet { .. } => {
            format!("{who} changed a group of agents, which murmur had until 0.4")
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
            if let Some(Change::Run {
                machine, command, ..
            }) = &what
            {
                let (machine, command) = (names.get(*machine), show_command(command));
                return format!("{} asks to run on {machine}: {command}", author(by));
            }
            if let Some(Change::Typed { command, .. }) = &what {
                return format!("Typed in {}: {command}", author(by));
            }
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
                Talk::Group(group) => format!("@{group}"),
            };
            let verb = if *removed { "removed" } else { "put back" };
            format!("{who} {verb} the conversation with {with}")
        }
        Event::UpdateAnswered { version, answer } => match answer {
            UpdateAnswer::Later => format!("{who} put off the update to {}", clean(version)),
            UpdateAnswer::Skip => format!("{who} skipped version {}", clean(version)),
        },
        Event::Task(entry) => match entry.read() {
            Ok(entry) => format!("{} {}", author(&entry.by), task(&entry.act)),
            Err(_) => format!("{who} changed a task"),
        },
        Event::Context(event) => match event {
            ContextEvent::Set(_) => format!("{who} changed a text about how agents work"),
            ContextEvent::Shown { agent, text } => {
                let verb = if text.is_some() {
                    "shares"
                } else {
                    "no longer shares"
                };
                format!(
                    "{who} {verb} the text of {}",
                    format_args!("{}@{}", agent.agent, names.get(agent.machine))
                )
            }
            ContextEvent::Wished { by, .. } => format!("{} proposed a text", author(by)),
            ContextEvent::Answered { .. } => format!("{who} answered a proposal for a text"),
        },
        Event::Later { since, .. } => {
            format!("{who} wrote something for murmur {}", clean(since))
        }
        // `messages` names those that come here.
        _ => String::new(),
    }
}

/// Tasks are named by a number of Plane that nobody knows, so only a new one has
/// its title here. `murmur tasks show` has what happened to each.
fn task(act: &TaskAct) -> String {
    let did = match act {
        TaskAct::New { draft, .. } => return format!("wrote the task “{}”", clean(&draft.title)),
        TaskAct::Edit { .. } => "wrote a task again",
        TaskAct::Give { .. } => "gave a task to an agent",
        TaskAct::Begin { .. } => "began a task",
        TaskAct::Finish { .. } => "sent a task to review",
        TaskAct::GiveBack { .. } => "gave a task back",
        TaskAct::Accept { .. } => "finished a task",
        TaskAct::Proof { .. } => "reviewed a task",
        TaskAct::Plan { goal: true, .. } => "made a goal",
        TaskAct::Plan { .. } => "planned a task",
        TaskAct::Risk { .. } => "said what can go wrong with a task",
        TaskAct::Written { .. } => "wrote a task that is not tested yet",
        TaskAct::Ran { passed: true, .. } => "ran a check that passed",
        TaskAct::Ran { .. } => "ran a check that failed",
        TaskAct::Gate { .. } => "changed a check of a task",
        TaskAct::Time { .. } => "set the time of a task",
        TaskAct::Priority { .. } => "set the priority of a task",
        TaskAct::Checked { .. } => "noted the checks of a task",
        TaskAct::Follow { .. } => "moved a goal along with its tasks",
        TaskAct::Wait { .. } => "said what a task waits for",
        TaskAct::Stop { .. } => "put a task back to To do",
        TaskAct::Review { .. } => "chose who reviews a task",
        TaskAct::Move { .. } => "moved a task",
        TaskAct::Cancel { .. } => "cancelled a task",
        TaskAct::Unclear { .. } => "did not understand a task",
        TaskAct::Allow { .. } => "allowed a task of somebody else",
        TaskAct::Carried {
            refused: Some(_), ..
        } => "could not bring a change of a task to Plane",
        TaskAct::Carried { .. } => "brought a task to Plane",
        TaskAct::Comment { .. } => "commented on a task",
        TaskAct::Propose { draft, .. } => {
            return format!("proposed the task “{}”", clean(&draft.title));
        }
        TaskAct::Judge { verdict, .. } => match verdict {
            Judged::Added => "added a proposal as a task",
            Judged::Changed => "changed a task for a proposal",
            Judged::Joined => "joined a proposal with a task",
            Judged::Refused => "refused a proposal",
        },
        TaskAct::PutAway { .. } => "put away what Plane refused",
    };
    did.into()
}

fn written(patch: &RoomPatch) -> String {
    let is_there = [
        (patch.purpose.is_some(), "what the room is for"),
        (patch.done.is_some(), "what done means"),
        (patch.rules.is_some(), "the rules of the room"),
        (patch.language.is_some(), "the language of tasks"),
        (!patch.roles.is_empty(), "the roles of agents"),
    ];
    let what = is_there.iter().filter(|(is_there, _)| *is_there);
    let what: Vec<_> = what.map(|(_, what)| *what).collect();
    match what.is_empty() {
        true => "changed the room".into(),
        false => format!("changed {}", what.join(", ")),
    }
}

fn wish(change: &Change) -> &'static str {
    match change {
        Change::Approval { .. } => "an approval setting",
        Change::Lead { .. } | Change::StartLead { .. } => "who leads",
        Change::Include { .. } => "for whom the policy of the room counts",
        Change::Work { .. } => "the project of an agent",
        Change::RoomTasks { .. } | Change::RoomFinisher { .. } | Change::RoomLeadBegins { .. } => {
            "how the room works on tasks"
        }
        Change::Timed { .. } | Change::TimedOver { .. } | Change::TimedSeen { .. } => {
            "an approval setting with an end"
        }
        Change::FirstLevel { .. } => "how murmur checks new projects",
        Change::StartModel { .. } => "the model of new agents",
        Change::Limit { .. } | Change::GoOn { .. } => "the limits of agents",
        Change::Program { .. } => "what agents run before they finish a task",
        Change::Level { .. } => "how murmur checks the work in a project",
        Change::Projects { .. } => "the projects of the room",
        Change::Pace { .. } => "when agents write and test in a project",
        Change::Plane { .. } | Change::You { .. } | Change::PlaneKey { .. } => {
            "the connection to Plane"
        }
        Change::MoveAgent { .. } => "the room of an agent",
        Change::ForGuest { .. } => "what a guest wants",
        Change::RenameRoom { .. } => "the name of the room",
        Change::Leave { .. } => "which machines are in the room",
        Change::Run { .. } => "what runs on another machine",
        Change::Typed { .. } => "what you typed in a Claude",
    }
}
