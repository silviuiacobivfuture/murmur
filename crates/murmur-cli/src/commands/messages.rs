//! How log entries look, wherever they are listed.

mod news;
mod roles;

use std::collections::HashMap;

use murmur_core::{Label, MachineId};
use murmur_proto::{Attachment, Delivery, Event, Item, Message, Order, Sender, Status};

use super::{agents::policy_name, subagents};
use crate::{
    ids::{attachments, short, short_hash},
    look::{Look, State, Tone, delivery_state, hold_state},
    text::{bytes, clean, clean_lines, count, indent, width},
};

const PREVIEW_LINES: usize = 6;

/// To whom else a message went, after the names of the two.
fn group(name: Option<&Label>) -> String {
    name.map_or(String::new(), |name| format!(" (@{name})"))
}

/// Whether an entry means anything to a person. Progress is shown as the state
/// of its message instead.
pub fn is_visible(item: &Item) -> bool {
    !matches!(item.event, Event::Progress { .. } | Event::Reason { .. })
}

/// The Human is never shown in the form of an agent address.
pub fn sender(message: &Message, item: &Item) -> String {
    if item.by_murmur {
        return "murmur itself".into();
    }
    let machine = &item.machine;
    let other = item.other_human.as_deref().map(clean);
    match (&message.from, other) {
        (Sender::Agent(name), None) => format!("{name}@{machine}"),
        (Sender::Agent(name), Some(other)) => format!("{name}@{machine} (of {other})"),
        (Sender::User, None) => match item.by_guest.as_deref().map(clean) {
            Some(guest) => format!("{guest}, for you, on {machine}"),
            None => format!("Human on {machine}"),
        },
        (Sender::User, Some(other)) => format!("{other} on {machine}"),
    }
}

/// What the log does not say itself: current machine names, since entries name
/// machines by key, and which agents are there.
pub struct Names {
    machines: HashMap<MachineId, String>,
    status: Status,
}

impl Names {
    pub fn new(status: &Status, items: &[Item]) -> Self {
        // Removed machines are only named in the log.
        let logged = items.iter().rev().filter_map(|item| match &item.event {
            Event::MachineJoined { machine, name } | Event::MachineRenamed { machine, name } => {
                Some((*machine, name.to_string()))
            }
            _ => None,
        });
        let current = status.machines.iter().map(|m| (m.id, m.name.to_string()));
        Self {
            machines: logged.chain(current).collect(),
            status: status.clone(),
        }
    }

    /// How far a message got, or what it waits for.
    pub fn state(&self, item: &Item) -> Option<State> {
        let state = item.state?;
        if state == Delivery::Queued
            && let Event::Message(message) = &item.event
        {
            // One of the two is this machine.
            let machines = [&message.to.machine, &item.machine];
            let mut waits = machines.into_iter();
            if waits.any(|name| self.status.waits_for_version(name).is_some()) {
                return Some(("⇅", "waits for the same version", Tone::Move));
            }
        }
        if item.taken_back {
            return Some(("↩", "taken back", Tone::Quiet));
        }
        if let Event::ToSubagent { .. } = &item.event {
            return Some(subagents::state(state));
        }
        let hold = match &item.event {
            Event::Message(message) => self.status.hold(&message.to, state),
            _ => None,
        };
        Some(hold.map_or_else(|| delivery_state(state), hold_state))
    }

    fn get(&self, id: MachineId) -> String {
        let unknown = || format!("machine {}...", crate::json::hex(&id.0[..3]));
        self.machines.get(&id).cloned().unwrap_or_else(unknown)
    }
}

pub fn summary(names: &Names, item: &Item) -> String {
    let who = &item.machine;
    match &item.event {
        Event::Message(message) => {
            let group = group(message.group.as_ref());
            format!("{} → {}{group}", sender(message, item), message.to)
        }
        Event::ToSubagent { message, subagent } => {
            let title = subagent.read().unwrap_or_default().title();
            let from = sender(message, item);
            format!("{from} → {} › subagent {}", message.to, clean(&title))
        }
        Event::Progress { state, .. } => {
            format!("{who} marked a message {}", delivery_state(*state).1)
        }
        Event::Answer(answer) => {
            let group = group(answer.group.as_ref());
            format!("{}@{who} → you{group}", answer.from)
        }
        Event::Question(question) => format!("{}@{who} asks you", question.from),
        Event::TakenBack { message } => format!("{who} took back message {}", short(*message)),
        Event::Reason { message, .. } => {
            format!("{who} explained message {}", short(*message))
        }
        Event::Lead { machine, agent } => {
            format!("{who} made {agent}@{} the lead", names.get(*machine))
        }
        Event::NetNamed { net, name } => {
            let net = clean(&net.tailnet);
            match name {
                Some(name) => format!("{who} trusts the network {net} as {name}"),
                None => format!("{who} no longer trusts the network {net}"),
            }
        }
        Event::NetAllowed {
            net,
            machine,
            allowed,
        } => {
            let (machine, net) = (names.get(*machine), clean(&net.tailnet));
            let verb = if *allowed { "put" } else { "took" };
            let way = if *allowed { "on" } else { "off" };
            format!("{who} {verb} {machine} {way} the network {net}")
        }
        Event::RoomMoved { net } => {
            format!("{who} moved the room to {}", clean(&net.tailnet))
        }
        Event::ClipText(_) => format!("{who} shared text"),
        Event::ClipFiles(files) if files.is_empty() => format!("{who} cleared the clipboard"),
        Event::ClipFiles(files) => {
            format!("{who} shared {}", Attachment::counted(files))
        }
        Event::MachineJoined { name, .. } => format!("{name} joined the room"),
        Event::MachineOf { machine, .. } => {
            format!("{} belongs to an invited Human", names.get(*machine))
        }
        Event::HumanNamed { human: None, name } => format!("this room belongs to {name}"),
        Event::HumanNamed { name, .. } => format!("{name} was invited to this room"),
        Event::MachineRemoved { machine, .. } => format!("{who} removed {}", names.get(*machine)),
        Event::MachineRenamed { machine, name } if names.get(*machine) == name.as_str() => {
            format!("{who} gave a machine the name {name}")
        }
        Event::MachineRenamed { machine, name } => {
            format!("{who} gave {} the name {name}", names.get(*machine))
        }
        Event::Decision { message, allow } => {
            let verb = if *allow { "allowed" } else { "denied" };
            format!("{who} {verb} message {}", short(*message))
        }
        Event::PolicySet {
            machine,
            agent,
            policy,
        } => {
            let machine = names.get(*machine);
            let target = match agent {
                Some(agent) => format!("{agent}@{machine}"),
                None => format!("agents on {machine}"),
            };
            match policy {
                Some(policy) => {
                    format!(
                        "{who} set the policy for {target} to {}",
                        policy_name(*policy)
                    )
                }
                None => format!("{who} cleared the policy for {target}"),
            }
        }
        Event::Order { machine, order } => {
            let machine = names.get(*machine);
            match order {
                Order::Update => format!("{who} asked {machine} to update murmur"),
                Order::Restart(agent) => format!("{who} asked to restart {agent}@{machine}"),
                Order::Start { .. } => {
                    format!("{who} asked {machine} to start a lead")
                }
            }
        }
        Event::AgentDismissed { machine, agent } => {
            format!("{who} removed {agent}@{}", names.get(*machine))
        }
        Event::Main { .. }
        | Event::LeadPlace { .. }
        | Event::RoleAsked { .. }
        | Event::RoleAnswered { .. }
        | Event::RoleClosed { .. }
        | Event::LeadWait { .. }
        | Event::LeadStep(_)
        | Event::LeadNotes(_)
        | Event::RouterSet(_)
        | Event::Routed(_)
        | Event::Phone { .. }
        | Event::PhonePass { .. }
        | Event::Dialog(_)
        | Event::DialogAnswer { .. }
        | Event::DialogClosed { .. } => roles::summary(names, item),
        Event::Task(_)
        | Event::TeamChanged { .. }
        | Event::TeamSet { .. }
        | Event::RoomSet { .. }
        | Event::AgentRenamed { .. }
        | Event::AgentNamed { .. }
        | Event::ChangeAsked { .. }
        | Event::ChangeAnswered { .. }
        | Event::Template { .. }
        | Event::RoomRenamed { .. }
        | Event::ConversationRemoved { .. }
        | Event::UpdateAnswered { .. }
        | Event::Context(_)
        | Event::Settled(_)
        | Event::Altered(_)
        | Event::Shared { .. }
        | Event::GuestDid { .. }
        | Event::Personal { .. }
        | Event::Bond { .. }
        | Event::Later { .. } => news::summary(names, item),
    }
}

/// An entry with its text below it.
pub fn block(look: &Look, names: &Names, item: &Item, full: bool) -> String {
    let title = summary(names, item);
    let time = look.time(item.timestamp.millis);
    let mut details = Vec::new();
    if let Some((symbol, word, tone)) = names.state(item) {
        details.push((format!("{symbol} {word}"), tone));
    }
    if matches!(
        item.event,
        Event::Message(_)
            | Event::ToSubagent { .. }
            | Event::Answer(_)
            | Event::Question(_)
            | Event::ClipText(_)
            | Event::ClipFiles(_)
    ) {
        details.push((short(item.id), Tone::Quiet));
    }
    let size = details
        .iter()
        .map(|(text, _)| width(text) + 2)
        .sum::<usize>();
    let one_line = look
        .width
        .is_none_or(|limit| width(&time) + 2 + width(&title) + size <= limit);
    let details: Vec<_> = details
        .iter()
        .map(|(text, tone)| look.paint(*tone, text))
        .collect();

    let mut text = format!(
        "{}  {}",
        look.paint(Tone::Quiet, &time),
        look.paint(Tone::Strong, &title)
    );
    if !details.is_empty() {
        text += if one_line { "  " } else { "\n  " };
        text += &details.join("  ");
    }
    text.push('\n');
    text + &body(look, &item.event, full) + &context(look, item)
}

/// What helps the Human to decide.
fn context(look: &Look, item: &Item) -> String {
    let mut text = String::new();
    let mut line = |name: &str, content: &str| {
        let content = clean_lines(content);
        if !content.trim().is_empty() {
            let content = indent(content.trim(), 8, look.width);
            let name = look.paint(Tone::Quiet, &format!("{name:<5}"));
            text += &format!("  {name} {}\n", content.trim());
        }
    };
    if let Some(note) = item.through_router() {
        line("router", note);
    } else if let Some(reason) = &item.reason {
        line("why", &reason.why);
        line("then", &reason.next);
    }
    if let Event::Question(question) = &item.event {
        line("why", &question.why);
        for (n, option) in question.options.iter().enumerate() {
            line(&(n + 1).to_string(), option);
        }
    }
    text
}

fn body(look: &Look, event: &Event, full: bool) -> String {
    let content = match event {
        Event::Message(message) | Event::ToSubagent { message, .. } => message.text.as_str(),
        Event::Answer(answer) => answer.text.as_str(),
        Event::Question(question) => question.text.as_str(),
        Event::ClipText(content) => content.as_str(),
        _ => "",
    };
    let mut text = String::new();
    if !content.is_empty() {
        let content = indent(clean_lines(content).trim_end(), 2, look.width);
        let total = content.lines().count();
        // A cut that hides one line would only replace it with a notice.
        if full || total <= PREVIEW_LINES + 1 {
            text += &content;
        } else {
            for line in content.lines().take(PREVIEW_LINES) {
                text += &format!("{line}\n");
            }
            let hidden = count(total - PREVIEW_LINES, "more line", "more lines");
            text += &format!("  {}\n", look.paint(Tone::Quiet, &format!("… {hidden}")));
        }
    }
    for file in attachments(event) {
        text += &format!("  {}\n", file_line(look, file));
    }
    text
}

fn file_line(look: &Look, file: &Attachment) -> String {
    let id = look.paint(Tone::Quiet, &short_hash(&file.hash));
    format!("+ {}  {}  {id}", file_name(file), bytes(file.size))
}

pub fn file_name(file: &Attachment) -> String {
    let name = clean(file.title());
    if name.trim().is_empty() {
        "unnamed file".into()
    } else if file.is_folder() {
        name + "/"
    } else {
        name
    }
}

/// The start of a text, on one line.
pub fn preview(event: &Event) -> String {
    let text = match event {
        Event::Message(message) | Event::ToSubagent { message, .. } => &message.text,
        Event::Answer(answer) => &answer.text,
        Event::Question(question) => &question.text,
        Event::ClipText(text) => text,
        _ => "",
    };
    // Far more than any terminal shows in one line.
    let start: String = text.trim_start().chars().take(500).collect();
    // Indented code would otherwise waste most of the line.
    let line = clean(&start.split_whitespace().collect::<Vec<_>>().join(" "));
    if !line.is_empty() {
        return line;
    }
    let names: Vec<_> = attachments(event).iter().map(file_name).collect();
    names.join(", ")
}
