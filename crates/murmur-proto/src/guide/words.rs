//! The texts of the guide, in the style of docs/STYLE.md.

use murmur_core::{Label, Policy};

use super::{
    ClaudeThere, GuideLine, GuideMark, GuideStep, Step, agents, chosen, own, without_keys, workers,
};
use crate::{Lack, MachineInfo, Status};

/// What installs murmur, and starts its setup.
pub const INSTALL: &str = "curl -fsSL https://github.com/silviuiacobivfuture/murmur/releases/latest/download/install.sh | sh";
pub const INSTALL_WINDOWS: &str =
    "irm https://github.com/silviuiacobivfuture/murmur/releases/latest/download/install.ps1 | iex";
const PLUGIN: &str = "murmur plugin install";

const NEW: &str = "New agent";
const NEW_AGENT: &str = "\"New agent\" starts one on any of your machines, in a window or in the background. In a \
     terminal, this does the same.";
const OPEN_SESSION: &str = "For a Claude session that is open already, type this in it.";

/// What speaks for each choice, and against it.
pub const ASK: &str = "Ask: You read each message first. The work waits until you answer.";
pub const AUTO: &str = "Auto: Messages arrive immediately, and the work goes on. An agent can start work that you \
     did not read. Auto needs a PIN.";

pub(super) fn step(status: &Status, step: Step, mark: GuideMark) -> GuideStep {
    // What was left out can still be done.
    let is_open = mark != GuideMark::Done;
    let (title, why) = about(step);
    GuideStep {
        step,
        mark,
        word: mark.word(),
        title,
        why,
        state: state(status, step, mark == GuideMark::Done),
        lines: lines(status, step, is_open),
        action: action(status, step, is_open),
        other: match step {
            Step::Passing if is_open => Some("Use Auto"),
            Step::Agents if is_open => Some("Add open sessions"),
            _ => None,
        },
        can_skip: step.can_skip() && is_open,
        is_extra: step.is_extra(),
    }
}

fn about(step: Step) -> (&'static str, &'static str) {
    match step {
        Step::Room => (
            "A room for this machine",
            "A room connects your machines and your agents.",
        ),
        Step::Machines => (
            "Your other machines",
            "Agents on all machines of a room can work together.",
        ),
        Step::Agents => (
            "Agents",
            "An agent is a Claude session that can send and get messages in the room.",
        ),
        Step::Roles => (
            "A lead and a worker",
            "The lead plans and gives out the work, and a worker does it.",
        ),
        Step::Passing => (
            "Messages between agents",
            "You decide if an agent can get a message that you did not read.",
        ),
        Step::Talk => (
            "Your first message",
            "The answer shows you that the room works.",
        ),
        Step::Keys => (
            "Copy and paste between machines",
            "With shortcuts, you copy on one machine and paste on another machine.",
        ),
        Step::Phone => (
            "Your phone",
            "On your phone, you can read answers and approve messages.",
        ),
        Step::Pin => (
            "A PIN",
            "The PIN proves that you decide, and not a program.",
        ),
        Step::Tasks => (
            "Tasks with Plane",
            "You write tasks in a list, and your agents share the work.",
        ),
        Step::Colleague => (
            "A colleague",
            "Your agents and the agents of a colleague can work in one room.",
        ),
    }
}

fn state(status: &Status, step: Step, is_done: bool) -> String {
    let room = status.room.as_ref().map_or("", Label::as_str);
    let this = status.machines.iter().find(|machine| machine.is_this);
    let this = this.map_or("This machine", |machine| machine.name.as_str());
    match step {
        Step::Room => format!("{this} is in the room {room}."),
        Step::Machines if is_done => {
            let names: Vec<_> = own(status).map(|machine| machine.name.as_str()).collect();
            format!("In the room: {}.", names.join(", "))
        }
        Step::Machines => format!("Only {this} is in the room."),
        Step::Agents => match (agents(status), is_done) {
            (0, _) => "No agent is in the room.".into(),
            (1, false) => "1 agent is in the room. A room needs two or more.".into(),
            (1, true) => "1 agent of yours is in the room.".into(),
            (count, _) => format!("{count} agents are in the room."),
        },
        Step::Roles => roles(status, is_done),
        Step::Passing => match chosen(status) {
            Some(Policy::Ask) => "Ask is set.".into(),
            Some(Policy::Auto) => "Auto is set.".into(),
            Some(Policy::Inbox) => "Inbox is set: agents get messages at their next turn.".into(),
            Some(Policy::Block) => "Block is set: agents get no messages from other agents.".into(),
            None => "You did not choose yet. murmur asks you about each message.".into(),
        },
        Step::Talk if is_done => "Your agents get messages and answer.".into(),
        Step::Talk => match &status.lead {
            Some(lead) => format!("Write to {lead}. The answer then appears in the Inbox."),
            None if agents(status) > 0 => {
                "Write to an agent. The answer then appears in the Inbox.".into()
            }
            None => "Add an agent first.".into(),
        },
        Step::Keys if is_done => "The shortcuts are set.".into(),
        Step::Keys => "The shortcuts are not set on all machines.".into(),
        Step::Phone if is_done => {
            let names: Vec<_> = status.phones.iter().map(Label::as_str).collect();
            format!("Paired: {}.", names.join(", "))
        }
        Step::Phone => "No phone is paired.".into(),
        Step::Pin if is_done => "The PIN is set.".into(),
        Step::Pin => "No PIN is set.".into(),
        Step::Tasks if is_done => "Plane is connected.".into(),
        Step::Tasks => "Plane is not connected.".into(),
        Step::Colleague if is_done => format!("{} people are in the room.", status.humans.len()),
        Step::Colleague => "Only you are in the room.".into(),
    }
}

fn roles(status: &Status, is_done: bool) -> String {
    let lacks = &status.settings.lacks;
    match (&status.lead, workers(status).len()) {
        (Some(lead), 1) if is_done => format!("{lead} leads. 1 other agent is there."),
        (Some(lead), count) if is_done => format!("{lead} leads. {count} other agents are there."),
        (Some(_), _) if lacks.contains(&Lack::Worker) => "The room needs a worker.".into(),
        (None, _) if !lacks.contains(&Lack::Worker) => "The room needs a lead.".into(),
        _ => "The room needs a lead and a worker.".into(),
    }
}

fn line(text: impl Into<String>, copy: Option<&str>) -> GuideLine {
    GuideLine {
        text: text.into(),
        copy: copy.map(Into::into),
    }
}

/// The room belongs to somebody else.
fn is_guest(status: &Status) -> bool {
    let owner = status.humans.iter().find(|human| human.is_owner);
    owner.is_some_and(|owner| !owner.is_you)
}

fn lines(status: &Status, step: Step, is_open: bool) -> Vec<GuideLine> {
    match step {
        Step::Machines if is_guest(status) => vec![
            line(
                "This room is not yours. Type this here. It makes an invitation for your other machine.",
                Some("murmur invite"),
            ),
            line(
                "Then type this on the other machine.",
                Some("murmur accept"),
            ),
        ],
        Step::Machines => {
            let room = status.room.as_ref().map_or("", Label::as_str);
            vec![
                line(
                    "On Linux or macOS: Open a terminal on the other machine, and paste this.",
                    Some(INSTALL),
                ),
                line(
                    "On Windows: Open PowerShell on the other machine, and paste this.",
                    Some(INSTALL_WINDOWS),
                ),
                line(
                    format!(
                        "Setup then starts there and finds the room {room}. Choose \"Log in with your murmur password\", and type it."
                    ),
                    None,
                ),
                line("The machine appears here when it is in the room.", None),
            ]
        }
        Step::Agents => {
            let all = own(status).filter_map(|machine| machine_line(machine));
            let mut lines: Vec<_> = all.collect();
            if is_open {
                lines.push(line(NEW_AGENT, Some("murmur agents start")));
                lines.push(line(OPEN_SESSION, Some(&join(status))));
            }
            lines
        }
        Step::Passing => vec![line(ASK, None), line(AUTO, None)],
        Step::Keys if is_open => {
            let names: Vec<_> = without_keys(status).map(|one| one.name.as_str()).collect();
            let text = match names.as_slice() {
                [] => "Type this on each machine.".into(),
                names => format!("Type this on {}.", names.join(" and on ")),
            };
            vec![line(text, Some("murmur hotkeys install"))]
        }
        _ => Vec::new(),
    }
}

/// What brings a Claude into the room that is shown.
fn join(status: &Status) -> String {
    match &status.room {
        Some(room) if status.rooms.len() > 1 => format!("/murmur in {room}"),
        _ => "/murmur".into(),
    }
}

/// What a machine needs before a Claude there can take part.
fn machine_line(machine: &MachineInfo) -> Option<GuideLine> {
    let name = &machine.name;
    match machine.agents.len() {
        0 => {}
        1 => return Some(line(format!("{name}: 1 agent."), None)),
        count => return Some(line(format!("{name}: {count} agents."), None)),
    }
    if !machine.online {
        return Some(line(format!("{name}: It is offline."), None));
    }
    let tools = machine.facts.as_ref().and_then(|facts| facts.tools);
    Some(match tools.map(|tools| tools.claude) {
        Some(ClaudeThere::Missing) => line(
            format!("{name}: Claude Code is not installed. Install it from this address."),
            Some("https://claude.com/claude-code"),
        ),
        Some(ClaudeThere::NoPlugin) => line(
            format!("{name}: Claude Code does not know murmur. Type this in a terminal there."),
            Some(PLUGIN),
        ),
        Some(ClaudeThere::Ready) | None => return None,
    })
}

fn action(status: &Status, step: Step, is_open: bool) -> Option<&'static str> {
    let lacks = &status.settings.lacks;
    Some(match step {
        Step::Agents => NEW,
        _ if !is_open => return None,
        Step::Room => return None,
        Step::Machines if is_guest(status) => "Copy the command",
        Step::Machines => "Copy for Linux or macOS",
        Step::Roles if agents(status) == 0 => NEW,
        Step::Roles if status.lead.is_none() || lacks.contains(&Lack::Lead) => "Choose the lead",
        // The lead alone cannot be the worker.
        Step::Roles if workers(status).is_empty() => NEW,
        Step::Roles => "Choose a worker",
        Step::Passing => "Keep Ask",
        Step::Talk if agents(status) == 0 => return None,
        Step::Talk => "Write a message",
        Step::Keys => "Copy the command",
        Step::Phone if status.web.is_none() => "Turn on the web page",
        Step::Phone => "Pair a phone",
        Step::Pin => "Set a PIN",
        Step::Tasks => "Connect Plane",
        Step::Colleague => "Invite a colleague",
    })
}
