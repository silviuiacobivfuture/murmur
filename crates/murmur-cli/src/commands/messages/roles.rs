//! Log lines about roles, phones, and what Claude Code asked.

use murmur_proto::{Ask, Closed, DialogReply, Event, Item, Role, RoleEnd};

use super::{Names, short};

fn role(role: Role) -> &'static str {
    match role {
        Role::Main => "the main machine",
        Role::Home => "the session's home",
    }
}

/// Empty for any other event.
pub(super) fn summary(names: &Names, item: &Item) -> String {
    let who = &item.machine;
    match &item.event {
        Event::Main { page: false, .. } => format!("{who} turned the page off"),
        Event::Main { main, .. } => format!("{} became the main machine", names.get(*main)),
        Event::SessionHome { machine } => {
            format!("{} became the session's home", names.get(*machine))
        }
        Event::RoleAsked {
            role: moved, to, ..
        } => format!(
            "{who} asked to make {} {}",
            names.get(*to),
            self::role(*moved)
        ),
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
        Event::OrchestratorWait { .. } => {
            format!("{who} waits for the orchestrator to come back")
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
