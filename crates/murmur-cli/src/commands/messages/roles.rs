//! Log lines about roles, phones, and what Claude Code asked.

use murmur_proto::{Ask, Closed, DialogReply, Event, Item, LeadStep, Role, RoleEnd, RouterStep};

use super::{Names, short};
use crate::text::{clean, count, fit};

/// The room has the whole text.
const MAX_QUICK: usize = 300;

/// Empty for any other event.
pub(super) fn summary(names: &Names, item: &Item) -> String {
    let who = &item.machine;
    match &item.event {
        Event::Main { page: false, .. } => format!("{who} turned the page off"),
        Event::Main { main, .. } => format!("{} became the main machine", names.get(*main)),
        Event::LeadPlace { machine } => {
            format!("new leads start on {}", names.get(*machine))
        }
        Event::RoleAsked {
            role: moved, to, ..
        } => {
            let to = names.get(*to);
            match moved {
                Role::Main => format!("{who} asked to make {to} the main machine"),
                Role::Lead => format!("{who} asked that new leads start on {to}"),
            }
        }
        Event::RoleAnswered { request, allow, .. } => {
            let verb = if *allow { "accepted" } else { "refused" };
            format!("{who} {verb} request {}", short(*request))
        }
        Event::RoleClosed { request, how } => {
            let how = match how {
                RoleEnd::Done => "is done",
                RoleEnd::Failed => "failed",
                RoleEnd::Expired => "was not answered in time",
                RoleEnd::Withdrawn => "was withdrawn",
                RoleEnd::Overtaken => "is no longer needed",
            };
            format!("request {} {how}", short(*request))
        }
        Event::LeadStep(step) => match step.read() {
            Ok(LeadStep::Takes { agent, started, .. }) => {
                let how = if started {
                    "was started and leads"
                } else {
                    "took over the lead"
                };
                format!("{agent}@{who} {how}")
            }
            Ok(LeadStep::Renamed { agent, .. }) => format!("the lead is called {agent}@{who} now"),
            Ok(LeadStep::Starts { .. }) => format!("{who} starts a new lead"),
            Ok(LeadStep::Placed { why, record, .. }) => why.words(who, &record),
            Ok(LeadStep::Kept { .. }) => "only murmur chooses the lead from now on".into(),
            Ok(LeadStep::Removed { .. }) => "the lead was removed from the room".into(),
            Err(_) => String::new(),
        },
        Event::LeadNotes(notes) => match notes.read() {
            Ok(notes) => format!("{}@{who} wrote notes for the next lead", notes.agent),
            Err(_) => String::new(),
        },
        Event::RouterSet(set) => match set.read() {
            Ok(set) if set.on => format!("{who} turned the router on"),
            Ok(_) => format!("{who} turned the router off"),
            Err(_) => String::new(),
        },
        Event::Routed(step) => match step.read() {
            Ok(RouterStep::Handed(one)) => {
                let by = if one.by_human { "You" } else { "The router" };
                let note = match one.note.as_str() {
                    "" => String::new(),
                    note => format!(": {}", clean(note)),
                };
                let message = short(one.message);
                format!(
                    "{by} sent {message} to {} in {}{note}",
                    one.to, one.room_name
                )
            }
            Ok(RouterStep::Quick(one)) => {
                let files = match one.files {
                    0 => String::new(),
                    files => format!(" ({})", count(files, "file", "files")),
                };
                format!(
                    "You wrote to {} in {} without the router{files}: {}",
                    one.to,
                    one.room_name,
                    fit(&clean(&one.text), MAX_QUICK)
                )
            }
            Ok(RouterStep::Needed) => "a router is needed".into(),
            Err(_) => String::new(),
        },
        Event::LeadWait { .. } => {
            format!("{who} waits for the lead to come back")
        }
        Event::Phone { name: None, .. } => format!("{who} removed a phone"),
        Event::Phone {
            name: Some(name), ..
        } => format!("{who} added the phone {name}"),
        Event::PhonePass { machine, .. } => {
            format!("{who} let a phone in on {}", names.get(*machine))
        }
        Event::Dialog(dialog) => match dialog.ask {
            Ask::Questions(_) => format!("{}@{who} asks you", dialog.from),
            Ask::Permission(_) => format!("{}@{who} asks to use a tool", dialog.from),
        },
        Event::DialogAnswer { dialog, reply } => {
            let verb = match reply {
                DialogReply::Picks(_) => "answered",
                DialogReply::Allow(true) => "allowed",
                DialogReply::Allow(false) => "denied",
            };
            format!("{who} {verb} question {}", short(*dialog))
        }
        Event::DialogClosed { dialog, how } => {
            let how = match how {
                Closed::Murmur(_) => "was answered",
                Closed::Terminal => "was answered in the terminal",
                Closed::Cancelled => "was withdrawn",
                Closed::Expired => "was not answered in time",
            };
            format!("question {} {how}", short(*dialog))
        }
        _ => String::new(),
    }
}
