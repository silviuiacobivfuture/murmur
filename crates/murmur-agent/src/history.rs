//! Pages of the room's history, without what an agent may not read.

use murmur_core::{Address, MachineId};
use murmur_proto::{Event, Item, LeadStep, Message, Sender, Status};

use crate::{frame, identity::Identity, ids, text};

/// Texts are shortened to this when more than one entry is shown.
const EXCERPT: usize = 1_500;

/// Why a message must stay hidden from `me`, or `None` if it may be read.
///
/// History holds messages the Human has not approved, or has rejected. Reading
/// them here would go around that decision.
pub(crate) fn visible(item: &Item, message: &Message, me: &Address) -> Option<&'static str> {
    let is_mine = item.machine == me.machine
        && matches!(&message.from, Sender::Agent(name) if *name == me.agent);
    let is_from_human = message.from == Sender::User && item.other_human.is_none();
    if is_mine || is_from_human {
        return None;
    }
    frame::hidden_reason(item.state)
}

pub(crate) fn page(items: &[Item], limit: u16, me: &Identity) -> String {
    let Some(oldest) = items.last() else {
        return "Nothing here. Messages, clips and changes appear in the history once \
                there are any.\n"
            .into();
    };
    let max = if limit == 1 {
        frame::TOOL_BUDGET
    } else {
        EXCERPT
    };
    let mut out = String::from("Newest first.\n");
    let mut next = oldest.timestamp;
    let mut is_cut = false;
    for (index, item) in items.iter().enumerate() {
        let entry = entry(item, max, me);
        if index > 0 && text::units(&out) + text::units(&entry) > frame::TOOL_BUDGET {
            is_cut = true;
            break;
        }
        out += &entry;
        next = item.timestamp;
    }
    if is_cut || items.len() == usize::from(limit) {
        out += &format!(
            "For older entries, call history with before \"{}\".\n",
            ids::position(next)
        );
    } else {
        out += "This is the start of the history.\n";
    }
    out
}

fn entry(item: &Item, max: usize, me: &Identity) -> String {
    let sent = text::utc(item.timestamp.millis);
    let machine = |id: MachineId| machine_name(&me.status, id);
    let change = match &item.event {
        Event::Message(message) => {
            return frame::message(item, message, max, visible(item, message, &me.address));
        }
        Event::ToSubagent { message, subagent } => {
            if message.to != me.address {
                return String::new();
            }
            let shown = text::block(&message.text, max);
            let subagent = subagent.read().unwrap_or_default();
            let title = text::quoted(&subagent.title(), 200);
            return format!(
                "{sent}: the Human wrote to your subagent {title}, for it alone\n{}\n",
                shown.text
            );
        }
        // The clipboard is the Human's own, and may hold anything.
        Event::ClipText(_) | Event::ClipFiles(_) => return String::new(),
        Event::Answer(answer) => {
            let from = format!("{}@{}", answer.from, item.machine);
            // What the Human and another agent talk about is between them.
            if me.address.to_string() != from {
                return String::new();
            }
            let shown = text::block(&answer.text, max);
            return format!("{sent}: you answered the Human\n{}\n", shown.text);
        }
        Event::Order { .. } | Event::TakenBack { .. } => return String::new(),
        // Between the Human, their machines, and Claude Code itself.
        Event::Main { .. }
        | Event::LeadPlace { .. }
        | Event::RoleAsked { .. }
        | Event::RoleAnswered { .. }
        | Event::RoleClosed { .. }
        | Event::LeadWait { .. }
        // The tool `room` shows them to those who need them.
        | Event::LeadNotes(_)
        | Event::RouterSet(_)
        | Event::Routed(_)
        | Event::Phone { .. }
        | Event::PhonePass { .. }
        | Event::Dialog(_)
        | Event::DialogAnswer { .. }
        | Event::DialogClosed { .. }
        | Event::ChangeAsked { .. }
        | Event::ChangeAnswered { .. }
        | Event::Template { .. }
        | Event::ConversationRemoved { .. }
        | Event::UpdateAnswered { .. }
        | Event::AgentNamed { .. }
        // Agents get tasks with their tools, and what waits once it counts.
        | Event::Task(_)
        | Event::Context(_) | Event::Later { .. } | Event::Settled(_) | Event::Altered(_)
        | Event::Shared { .. }
        | Event::GuestDid { .. }
        | Event::Personal { .. }
        | Event::Bond { .. } => return String::new(),
        // Each message already shows whether it was delivered.
        Event::Progress { .. } | Event::Decision { .. } | Event::Reason { .. } => {
            return String::new();
        }
        Event::Question(question) => {
            let from = format!("{}@{}", question.from, item.machine);
            if me.address.to_string() != from {
                return String::new();
            }
            let shown = text::block(&question.text, max);
            let id = ids::short(item.id);
            return format!("{sent}: you asked the Human, id {id}\n{}\n", shown.text);
        }
        // Which networks there are is not the agents' concern. If this machine
        // is on the wrong one, the status says so.
        Event::NetNamed { .. } | Event::NetAllowed { .. } | Event::RoomMoved { .. } => {
            return String::new();
        }
        Event::Lead { machine: id, agent } => {
            format!("{agent}@{} became the lead", machine(*id))
        }
        Event::LeadStep(step) => match step.read() {
            Ok(LeadStep::Takes { agent, .. }) => {
                format!("{agent}@{} took over as the lead", item.machine)
            }
            _ => return String::new(),
        },
        Event::MachineJoined { name, .. } => format!("{name} joined the room"),
        Event::MachineRemoved { machine: id, .. } => {
            format!("{} left or was removed", machine(*id))
        }
        Event::MachineOf { machine: id, .. } => {
            format!("{} belongs to an invited Human", machine(*id))
        }
        Event::HumanNamed { human: None, name } => format!("the room belongs to {name}"),
        Event::HumanNamed { name, .. } => format!("{name} is invited to the room"),
        Event::MachineRenamed { machine: id, name } => {
            format!("the machine {} is now called {name}", machine(*id))
        }
        Event::RoomRenamed { name } => format!("the room is called {name} now"),
        Event::AgentRenamed { from, to, .. } => {
            let here = &item.machine;
            format!("{from}@{here} is called {to}@{here} now")
        }
        Event::RoomSet { .. } => "the texts or roles of the room changed".into(),
        // What versions until 0.4 wrote says nothing about the room of today.
        Event::TeamSet { .. } | Event::TeamChanged { .. } => return String::new(),
        Event::PolicySet {
            machine: id, agent, ..
        } => match agent {
            Some(agent) => format!("the receive policy of {agent}@{} changed", machine(*id)),
            None => format!("the receive policy of {} changed", machine(*id)),
        },
        Event::AgentDismissed { machine: id, agent } => {
            format!("{agent}@{} was removed from the room", machine(*id))
        }
    };
    format!("{sent}, from {}: {change}\n", item.machine)
}

fn machine_name(status: &Status, id: MachineId) -> String {
    status
        .machines
        .iter()
        .find(|machine| machine.id == id)
        .map_or_else(
            || format!("a former machine ({})", ids::hex(&id.0[..3])),
            |machine| machine.name.to_string(),
        )
}
