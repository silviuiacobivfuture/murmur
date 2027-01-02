//! Whose a room, a machine or a message is, and what follows from it. Each
//! Human decides alone about their own machines and agents.

use eframe::egui::{FontId, Response, Ui};
use murmur_core::Label;
use murmur_proto::{HumanInfo, Item, Lack, MachineInfo, RoomInfo, Status};

use crate::{
    icons, kit,
    text::{one_line, plural},
};

const UNNAMED: &str = "another Human";

/// What it means to share a room. Holds in both directions.
pub const TRUST: &str = "Share a room only with people you trust, such as colleagues in your \
    office. Messages from their agents can influence what yours do.";
pub const SEEN: [&str; 2] = [
    "The names of all Humans, machines and agents in this room, and what each agent is \
     working on now.",
    "Messages and files between their agents and yours. These wait for your approval, unless you \
     chose otherwise for an agent.",
];
pub const PRIVATE: [&str; 3] = [
    "What you copy and paste, and chats that they take no part in.",
    "Your other rooms, your PIN and your murmur password.",
    "Approvals, settings, restarts and updates of your own machines and agents. Only you decide \
     about those.",
];

/// The name of the Human a machine belongs to, if that is not this one.
pub fn other(machine: &MachineInfo) -> Option<&str> {
    let name = machine.human.as_ref().map_or(UNNAMED, Label::as_str);
    machine.is_foreign.then_some(name)
}

/// The same for the author of a message.
pub fn author(item: &Item) -> Option<String> {
    let name = one_line(item.other_human.as_deref()?, 64);
    Some(if name.is_empty() {
        UNNAMED.into()
    } else {
        name
    })
}

/// Who wrote what counts as the Human's own: a person with access, or they themselves.
pub fn own_author(item: &Item) -> String {
    match item.by_guest.as_deref() {
        Some(guest) => format!("{}, for you", one_line(guest, 64)),
        None => "You".into(),
    }
}

/// Goes after the name of something that belongs to another Human.
pub fn of(human: Option<&str>) -> String {
    human.map_or_else(String::new, |name| format!(" of {name}"))
}

/// Why nothing on a machine can be changed from here.
pub fn theirs(machine: &MachineInfo) -> Option<String> {
    other(machine).map(|name| format!("It belongs to {name}, who alone decides about it"))
}

/// The name of a machine and whose it is. A long name is cut, so that there is room
/// for that and as much again as `rest`.
pub fn named(ui: &mut Ui, machine: &MachineInfo, font: FontId, rest: f32) {
    let gap = ui.spacing().item_spacing.x;
    let whose = other(machine).map_or(0.0, |name| kit::badge_width(ui, icons::USER, name) + gap);
    let most = (ui.available_width() - whose - rest).max(40.0);
    ui.scope(|ui| {
        ui.set_max_width(most);
        kit::text(ui, machine.name.as_str(), font, None);
    });
    badge(ui, machine);
}

pub fn badge(ui: &mut Ui, machine: &MachineInfo) {
    if let (Some(name), Some(why)) = (other(machine), theirs(machine)) {
        kit::guest_badge(ui, name).on_hover_text(why);
    }
}

pub fn shown(status: &Status) -> Option<&RoomInfo> {
    status.rooms.iter().find(|room| room.is_shown)
}

/// Whose a room is, if it is not this Human's.
pub fn owner(room: &RoomInfo) -> Option<&str> {
    let name = room.owner.as_ref().map_or(UNNAMED, Label::as_str);
    (!room.is_own).then_some(name)
}

/// Marks a room of another Human wherever it is named.
pub fn mark(room: &RoomInfo) -> Option<String> {
    owner(room).map(|name| format!("of {name}, not yours"))
}

/// Why the room itself cannot be changed from here.
pub fn guest(status: &Status) -> Option<String> {
    let name = owner(shown(status)?)?;
    Some(format!(
        "This room belongs to {name}, who alone decides about it"
    ))
}

/// Everything about a room in one line.
pub fn summary(room: &RoomInfo) -> String {
    let mut facts = vec![mark(room).unwrap_or_else(|| "yours".into())];
    facts.push(format!(
        "{}, {} online",
        plural(room.machines as u64, "machine", "machines"),
        room.online
    ));
    if room.waiting > 0 {
        facts.push(format!("{} waiting for you", room.waiting));
    }
    facts.join(" · ")
}

/// What to call someone, and that it is you.
pub fn called(human: &HumanInfo) -> String {
    match (&human.name, human.is_you) {
        (Some(name), true) => format!("{name} (you)"),
        (Some(name), false) => name.to_string(),
        (None, true) => "You".into(),
        (None, false) => "The owner".into(),
    }
}

/// Before a machine becomes one of whoever made the invitation.
pub fn own_machine(machine: &str) -> String {
    format!(
        "This invitation makes {machine} one of the person who made it. They can then read its \
         messages in that room, and approve for its agents. If you did not make it yourself on \
         another machine of yours, stop."
    )
}

/// What the Human should know before sharing a room.
pub fn trust(ui: &mut Ui) {
    kit::note(ui, TRUST);
    let lists = [
        ("What each of you sees of the other", &SEEN[..]),
        ("What stays with each of you", &PRIVATE[..]),
    ];
    for (title, lines) in lists {
        ui.add_space(2.0);
        kit::heading(ui, title);
        for line in lines {
            bullet(ui, line);
        }
    }
}

fn bullet(ui: &mut Ui, line: &str) -> Response {
    ui.horizontal_top(|ui| {
        kit::faint(ui, "•");
        kit::note(ui, line)
    })
    .inner
}

/// What the room still needs before its lead can give out work.
pub fn lacks(status: &Status) -> Option<&'static str> {
    let lacks = &status.settings.lacks;
    match (lacks.contains(&Lack::Lead), lacks.contains(&Lack::Worker)) {
        (true, true) => Some("a worker, and murmur chooses a lead"),
        (true, false) => Some("a lead, which murmur chooses"),
        (false, true) => Some("a worker"),
        (false, false) => None,
    }
}
