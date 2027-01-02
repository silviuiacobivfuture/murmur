//! The texts of the guide, in the style of docs/STYLE.md.

use murmur_core::{Label, Policy};

use super::{
    ClaudeThere, GuideLine, GuideMark, GuideStep, SetupState, Step, agents, chosen, own,
    without_keys, workers,
};
use crate::{Lack, MachineInfo, Status};

/// What installs murmur, and starts its setup.
pub const INSTALL: &str = "curl -fsSL https://github.com/silviuiacobivfuture/murmur/releases/latest/download/install.sh | sh";
pub const INSTALL_WINDOWS: &str =
    "irm https://github.com/silviuiacobivfuture/murmur/releases/latest/download/install.ps1 | iex";
const PLUGIN: &str = "murmur plugin install";

/// What speaks for each choice, and against it.
pub const ASK: &str = "Ask: You read each message first. The work waits until you answer.";
pub const AUTO: &str = "Auto: Messages arrive immediately, and the work goes on. An agent can start work that you \
     did not read. Auto needs a PIN.";

/// The buttons of the steps that have two of them, so that each screen knows which is meant.
pub const CREATE: &str = "Create a room";
pub const JOIN: &str = "Join a room";
pub const LOG_IN: &str = "Log in there";
pub const START: &str = "Start my first agent";
pub const ADD_OPEN: &str = "Add an open Claude";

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
        other: other(status, step).filter(|_| is_open),
        can_skip: step.can_skip() && is_open,
        is_extra: step.is_extra(),
    }
}

pub(super) fn about(step: Step) -> (&'static str, &'static str) {
    match step {
        Step::Net => (
            "This machine is on the net",
            "murmur reaches your other machines through the net of Tailscale.",
        ),
        Step::Room => (
            "Your room and your password",
            "A room connects your machines and your agents. The password shows that it is you.",
        ),
        Step::Machines => (
            "Your other machines",
            "Agents on all machines of a room can work together.",
        ),
        Step::Agents => (
            "More agents",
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
            "The first agent answers",
            "An agent is a Claude session in the room. Its answer shows you that all works.",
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
        Step::Net => net(status),
        Step::Room if is_done => format!("{this} is in the room {room}."),
        Step::Room => elsewhere(status),
        Step::Machines if is_done => {
            let names: Vec<_> = own(status).map(|machine| machine.name.as_str()).collect();
            format!("In the room: {}.", names.join(", "))
        }
        Step::Machines => format!("Only {this} is in the room."),
        Step::Agents => match (agents(status), is_done) {
            (0, _) => "No agent is in the room.".into(),
            (1, false) => "1 agent is in the room. Two or more can share the work.".into(),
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
            None => match claude_here(status) {
                Some(ClaudeThere::Missing) => SetupState::NoClaude.words().what.into(),
                Some(ClaudeThere::NoPlugin) => SetupState::NoPlugin.words().what.into(),
                _ => SetupState::NoAgent.words().what.into(),
            },
        },
        Step::Keys if is_done => "The shortcuts are set.".into(),
        Step::Keys => "The shortcuts are not set on all machines.".into(),
        Step::Phone if is_done => {
            let names: Vec<_> = status.phones.iter().map(Label::as_str).collect();
            format!("Signed in: {}.", names.join(", "))
        }
        Step::Phone => "No phone is signed in.".into(),
        Step::Pin if is_done => "The PIN is set.".into(),
        Step::Pin => "No PIN is set.".into(),
        Step::Tasks if is_done => "Plane is connected.".into(),
        Step::Tasks => "Plane is not connected.".into(),
        Step::Colleague if is_done => format!("{} people are in the room.", status.humans.len()),
        Step::Colleague => "Only you are in the room.".into(),
    }
}

fn net(status: &Status) -> String {
    let facts = status.guide.as_ref();
    let found = facts.and_then(|facts| facts.net);
    let name = facts.and_then(|facts| facts.net_name.as_deref());
    match (found.unwrap_or(SetupState::OnNet), name) {
        (SetupState::OnNet, Some(name)) => format!("The net is {name}."),
        (found, _) => {
            let words = found.words();
            format!("{} {}", words.what, words.fix).trim_end().into()
        }
    }
}

/// Where the Human's room is, as long as this machine is in none.
fn elsewhere(status: &Status) -> String {
    let facts = status.guide.clone().unwrap_or_default();
    let names: Vec<_> = facts.elsewhere.iter().map(Label::as_str).collect();
    match names.as_slice() {
        [] if !facts.looked => "murmur looks for your other machines now.".into(),
        [] => SetupState::NoneFound.words().what.into(),
        names => format!("murmur runs on {} already.", names.join(" and on ")),
    }
}

fn claude_here(status: &Status) -> Option<ClaudeThere> {
    let this = own(status).find(|machine| machine.is_this)?;
    Some(this.facts.as_ref()?.tools?.claude)
}

/// No machine of the Human can have an agent before they install something.
fn needs_claude(status: &Status) -> bool {
    let missing = |machine: &MachineInfo| {
        let tools = machine.facts.as_ref().and_then(|facts| facts.tools);
        tools.is_some_and(|tools| tools.claude == ClaudeThere::Missing)
    };
    own(status).all(missing)
}

fn other(status: &Status, step: Step) -> Option<&'static str> {
    let facts = status.guide.as_ref()?;
    match step {
        Step::Passing => Some("Use Auto"),
        Step::Room if facts.elsewhere.is_empty() => Some(JOIN),
        Step::Room => Some(CREATE),
        Step::Talk if status.room.is_some() && agents(status) == 0 && !needs_claude(status) => {
            Some(ADD_OPEN)
        }
        _ => None,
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
        Step::Net if is_open => net_lines(status),
        Step::Room if is_open => vec![line(room_line(status), None)],
        Step::Agents => on_machines(status),
        // With an agent there, only its answer is missing.
        Step::Talk if is_open && status.room.is_some() && agents(status) == 0 => {
            on_machines(status)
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

fn on_machines(status: &Status) -> Vec<GuideLine> {
    let lines = own(status).filter_map(|machine| machine_line(status, machine));
    lines.collect()
}

/// The person does all of this. murmur changes nothing in Tailscale.
fn net_lines(status: &Status) -> Vec<GuideLine> {
    let found = status.guide.as_ref().and_then(|facts| facts.net);
    let Some(found) = found else {
        return Vec::new();
    };
    let words = found.words();
    let copy = match found {
        SetupState::NoTailscale => Some("https://tailscale.com/download"),
        SetupState::SignedOut => Some("tailscale login"),
        SetupState::TailscaleOff => Some("tailscale up"),
        SetupState::NoRights => Some("murmur doctor"),
        _ => None,
    };
    let mut lines = vec![line(words.why, None)];
    if let Some(copy) = copy {
        let text = match copy.starts_with("tailscale ") {
            true => "Type this in a terminal. On Linux, type `sudo` before it.",
            false if copy.starts_with("https") => "Open this address.",
            false => "Type this in a terminal.",
        };
        lines.push(line(text, Some(copy)));
    }
    lines.push(line("murmur goes on by itself when it is done.", None));
    lines
}

fn room_line(status: &Status) -> &'static str {
    let facts = status.guide.as_ref();
    match facts.is_some_and(|facts| !facts.elsewhere.is_empty()) {
        true => SetupState::RoomElsewhere.words().fix,
        false => SetupState::NoneFound.words().fix,
    }
}

/// What a machine needs before a Claude there can take part.
fn machine_line(status: &Status, machine: &MachineInfo) -> Option<GuideLine> {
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
    let join = match &status.room {
        Some(room) if status.rooms.len() > 1 => format!("/murmur in {room}"),
        _ => "/murmur".into(),
    };
    Some(match tools.map(|tools| tools.claude) {
        Some(ClaudeThere::Missing) => line(
            format!("{name}: Claude Code is not installed. Install it from this address."),
            Some("https://claude.com/claude-code"),
        ),
        Some(ClaudeThere::NoPlugin) => line(
            format!("{name}: Claude Code does not know murmur. Type this in a terminal there."),
            Some(PLUGIN),
        ),
        Some(ClaudeThere::Ready) | None => line(
            format!("{name}: Open Claude Code there, and type this in it."),
            Some(&join),
        ),
    })
}

fn action(status: &Status, step: Step, is_open: bool) -> Option<&'static str> {
    let lacks = &status.settings.lacks;
    Some(match step {
        Step::Agents => "Add agents",
        _ if !is_open => return None,
        Step::Net => return None,
        Step::Room => match status.guide.as_ref()?.elsewhere.is_empty() {
            true => CREATE,
            false => LOG_IN,
        },
        Step::Machines if is_guest(status) => "Copy the command",
        Step::Machines => "Copy for Linux or macOS",
        Step::Roles if agents(status) == 0 => "Add agents",
        Step::Roles if status.lead.is_none() || lacks.contains(&Lack::Lead) => "Choose the lead",
        // The lead alone cannot be the worker.
        Step::Roles if workers(status).is_empty() => "Add agents",
        Step::Roles => "Choose a worker",
        Step::Passing => "Keep Ask",
        Step::Talk if status.room.is_none() || agents(status) == 0 && needs_claude(status) => {
            return None;
        }
        Step::Talk if agents(status) == 0 => START,
        Step::Talk => "Write a message",
        Step::Keys => "Copy the command",
        Step::Phone if status.web.is_none() && status.roles.page_url.is_none() => {
            "Turn on the web page"
        }
        Step::Phone => "Open the page on a phone",
        Step::Pin => "Set a PIN",
        Step::Tasks => "Connect Plane",
        Step::Colleague => "Invite a colleague",
    })
}
