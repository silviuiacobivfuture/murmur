//! Whose a session, a machine or a message is, and what follows from it. Each
//! Human decides alone about their own machines and agents.

use eframe::egui::{Response, Ui};
use murmur_core::Label;
use murmur_proto::{HumanInfo, Item, MachineInfo, SessionInfo, Status};

use crate::{
    icons, kit,
    text::{one_line, plural},
    theme::Tone,
};

const UNNAMED: &str = "another Human";

/// What it means to share a session. Holds in both directions.
pub const TRUST: &str = "Share a session only with people you trust, such as colleagues in your \
    office. Messages from their agents can influence what yours do.";
pub const SEEN: [&str; 2] = [
    "The names of all Humans, machines, agents and teams in this session, and what each agent is \
     working on at the moment.",
    "Messages and files between their agents and yours. These wait for your approval, unless you \
     chose otherwise for an agent.",
];
pub const PRIVATE: [&str; 3] = [
    "What you copy and paste, and conversations that they take no part in.",
    "Your other sessions, your PIN and the session password.",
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

/// Goes after the name of something that belongs to another Human.
pub fn of(human: Option<&str>) -> String {
    human.map_or_else(String::new, |name| format!(" of {name}"))
}

/// Why nothing on a machine can be changed from here.
pub fn theirs(machine: &MachineInfo) -> Option<String> {
    other(machine).map(|name| format!("It belongs to {name}, who alone decides about it"))
}

pub fn badge(ui: &mut Ui, machine: &MachineInfo) {
    if let (Some(name), Some(why)) = (other(machine), theirs(machine)) {
        kit::badge(ui, icons::USER, name, Tone::Accent).on_hover_text(why);
    }
}

pub fn shown(status: &Status) -> Option<&SessionInfo> {
    status.sessions.iter().find(|session| session.is_shown)
}

/// Whose a session is, if it is not this Human's.
pub fn owner(session: &SessionInfo) -> Option<&str> {
    let name = session.owner.as_ref().map_or(UNNAMED, Label::as_str);
    (!session.is_own).then_some(name)
}

/// Marks a session of another Human wherever it is named.
pub fn mark(session: &SessionInfo) -> Option<String> {
    owner(session).map(|name| format!("of {name}, not yours"))
}

/// Why the session itself cannot be changed from here.
pub fn guest(status: &Status) -> Option<String> {
    let name = owner(shown(status)?)?;
    Some(format!(
        "This session belongs to {name}, who alone decides about it"
    ))
}

/// Everything about a session in one line.
pub fn summary(session: &SessionInfo) -> String {
    let mut facts = vec![mark(session).unwrap_or_else(|| "yours".into())];
    facts.push(format!(
        "{}, {} online",
        plural(session.machines as u64, "machine", "machines"),
        session.online
    ));
    if session.waiting > 0 {
        facts.push(format!("{} waiting for you", session.waiting));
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
pub const OWN_MACHINE: &str = "This invitation makes this machine one of the person who made it. \
                               They can then read its messages in that session, and approve for \
                               its agents. Go on only if you made it yourself, on another machine \
                               of yours.";

/// What the Human should know before sharing a session.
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
