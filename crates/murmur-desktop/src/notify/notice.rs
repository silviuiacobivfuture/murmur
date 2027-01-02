//! What a notification says. Text from other machines is cleaned here.

use std::collections::{HashMap, HashSet};

use murmur_core::{Address, Label, MachineId, Popups};
use murmur_proto::{
    Direction, Event, Failure, Item, Moving, NewsKind, PasteInfo, Sender, Status, Transfer,
};

use super::Subject;
use crate::text::one_line;

const MAX_NAME: usize = 60;
pub(super) const MAX_PREVIEW: usize = 200;
/// Without it, a question looks like a message that has already arrived.
fn how_to_answer(popups: Popups) -> &'static str {
    match popups {
        Popups::Buttons => "\nNot delivered yet. Allow or deny it here or in murmur.",
        _ => "\nNot delivered yet. Click to answer it in murmur.",
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Notice {
    /// Which type it is. The Human can turn each one off. `None` always shows: it tells
    /// what became of something that they just did.
    pub news: Option<NewsKind>,
    pub title: String,
    pub body: String,
    /// What it asks, so that it can be withdrawn. Some can be answered here.
    pub approval: Option<Subject>,
    /// An agent waits for the Human.
    pub asks: bool,
}

impl Notice {
    /// For one line of plain text, so without a message preview.
    pub fn line(&self) -> String {
        if self.approval.is_some() || self.body.is_empty() {
            return self.title.clone();
        }
        format!("{}: {}", self.title, self.body)
    }
}

/// How agents call themselves. Titles come from other machines.
#[derive(Default)]
pub(super) struct Titles {
    titles: HashMap<Address, String>,
    machines: HashMap<MachineId, Label>,
    /// Names that agents of several machines have.
    twins: HashSet<Label>,
    /// The room it is about, if this machine is in several.
    room: Option<String>,
}

impl Titles {
    pub fn new(status: &Status) -> Self {
        let agents = status.machines.iter().flat_map(|machine| {
            machine.agents.iter().map(|agent| {
                let address = Address {
                    agent: agent.name.clone(),
                    machine: machine.name.clone(),
                };
                (address, one_line(&agent.title, MAX_NAME))
            })
        });
        let (mut names, mut twins) = (HashSet::new(), HashSet::new());
        for agent in status.machines.iter().flat_map(|machine| &machine.agents) {
            if !names.insert(&agent.name) {
                twins.insert(agent.name.clone());
            }
        }
        let machines = status.machines.iter();
        Self {
            twins,
            titles: agents.filter(|(_, title)| !title.is_empty()).collect(),
            machines: machines.map(|m| (m.id, m.name.clone())).collect(),
            room: status
                .room
                .as_ref()
                .filter(|_| status.rooms.len() > 1)
                .map(ToString::to_string),
        }
    }

    /// Says which room a notice is about, if that is not clear.
    pub fn place(&self, mut notice: Notice) -> Notice {
        if let Some(room) = &self.room {
            let before = if notice.body.is_empty() { "" } else { "\n" };
            notice.body.push_str(&format!("{before}Room: {room}"));
        }
        notice
    }

    /// The title, or else the name, with the machine. It is always there, since a
    /// title can claim to be anyone. Where the name is on two machines, the whole
    /// address is there.
    pub fn of(&self, address: &Address) -> String {
        let title = self.titles.get(address);
        let title = title.filter(|title| *title != address.agent.as_str());
        match (title, self.twins.contains(&address.agent)) {
            (None, true) => address.to_string(),
            (Some(title), true) => format!("{title} ({address})"),
            (title, false) => {
                let title = title.map_or(address.agent.as_str(), String::as_str);
                format!("{title} on {}", address.machine)
            }
        }
    }
}

/// What another Human wants is a type of its own.
pub(super) fn of(item: &Item, own: NewsKind) -> NewsKind {
    match item.other_human {
        Some(_) => NewsKind::Person,
        None => own,
    }
}

pub(super) fn of_transfer(transfer: &Transfer) -> NewsKind {
    match transfer.direction {
        _ if transfer.failed => NewsKind::NotSent,
        Direction::Sending => NewsKind::Sent,
        Direction::Receiving => NewsKind::Received,
    }
}

/// Names the receiver as well, because every machine in the room is asked.
/// `None` if the item is not a message.
pub(super) fn approval(item: &Item, titles: &Titles, popups: Popups) -> Option<Notice> {
    let Event::Message(message) = &item.event else {
        return None;
    };
    let sender = match &message.from {
        Sender::User => {
            let who = item.other_human.as_deref().unwrap_or("You");
            format!("{who} on {}", item.machine)
        }
        Sender::Agent(agent) => {
            let address = Address {
                agent: agent.clone(),
                machine: item.machine.clone(),
            };
            let of = item.other_human.as_ref();
            let of = of.map_or(String::new(), |other| format!(", of {other}"));
            format!("{}{of}", titles.of(&address))
        }
    };
    // It may have been renamed since the message was written.
    let mut to = message.to.clone();
    if let Some(name) = titles.machines.get(&message.machine) {
        to.machine = name.clone();
    }
    let mut body = one_line(&message.text, MAX_PREVIEW);
    match message.attachments.len() {
        0 => {}
        1 => body.push_str(" (1 file)"),
        count => body.push_str(&format!(" ({count} files)")),
    }
    if body.is_empty() {
        body.push_str("(no text)");
    }
    if let Some(reason) = &item.reason {
        for (name, text) in [("Why", &reason.why), ("Then", &reason.next)] {
            let text = one_line(text, MAX_PREVIEW);
            if !text.is_empty() {
                body.push_str(&format!("\n{name}: {text}"));
            }
        }
    }
    body.push_str(how_to_answer(popups));
    Some(Notice {
        news: Some(of(item, NewsKind::Message)),
        title: format!("Allow {sender} to message {}?", titles.of(&to)),
        body: body.trim_start().to_owned(),
        approval: Some(Subject::Message(item.id)),
        asks: true,
    })
}

/// `None` if the item is not a question.
pub(super) fn question(item: &Item, titles: &Titles) -> Option<Notice> {
    let Event::Question(question) = &item.event else {
        return None;
    };
    let from = Address {
        agent: question.from.clone(),
        machine: item.machine.clone(),
    };
    Some(Notice {
        news: Some(of(item, NewsKind::Question)),
        title: format!("{} asks you", titles.of(&from)),
        body: one_line(&question.text, MAX_PREVIEW),
        approval: None,
        asks: true,
    })
}

/// `None` if the item is not an agent's answer to the Human.
pub(super) fn answer(item: &Item, titles: &Titles) -> Option<Notice> {
    let Event::Answer(answer) = &item.event else {
        return None;
    };
    let from = Address {
        agent: answer.from.clone(),
        machine: item.machine.clone(),
    };
    Some(Notice {
        news: Some(NewsKind::Answer),
        title: format!("{} answered you", titles.of(&from)),
        body: one_line(&answer.text, MAX_PREVIEW),
        approval: None,
        asks: false,
    })
}

/// The same for the router, which is in no room and has no title of its own.
pub(super) fn router(item: &Item) -> Option<Notice> {
    let Event::Answer(answer) = &item.event else {
        return None;
    };
    Some(Notice {
        news: Some(NewsKind::Answer),
        title: "The router answered you".into(),
        body: one_line(&answer.text, MAX_PREVIEW),
        approval: None,
        asks: false,
    })
}

/// The outcome of a transfer. `None` while it is still going on.
pub(super) fn transfer(transfer: &Transfer) -> Option<Notice> {
    if !transfer.failed && transfer.done < transfer.total {
        return None;
    }
    let name = one_line(&transfer.name, MAX_NAME);
    let what = match transfer.what {
        Moving::Message => "a message".to_owned(),
        Moving::Clip => "the clipboard".to_owned(),
        Moving::File if name.is_empty() => "a file".to_owned(),
        Moving::File => name,
    };
    let machine = &transfer.machine;
    let title = match (transfer.direction, transfer.failed) {
        (Direction::Sending, false) => format!("Sent {what} to {machine}"),
        (Direction::Receiving, false) => format!("Received {what} from {machine}"),
        (Direction::Sending, true) => format!("Could not send {what} to {machine}"),
        (Direction::Receiving, true) => format!("Could not receive {what} from {machine}"),
    };
    let body = match &transfer.why {
        _ if !transfer.failed => String::new(),
        Some(failure) => {
            let why = one_line(&failure.why, MAX_PREVIEW);
            format!("{why}. Fix: {}", one_line(&failure.fix, MAX_PREVIEW))
        }
        None => "Run `murmur status` to see if that machine is online.".into(),
    };
    Some(Notice {
        news: Some(of_transfer(transfer)),
        title,
        body,
        approval: None,
        asks: false,
    })
}

/// Asks whether an interrupted paste should continue.
pub(super) fn paste(paste: &PasteInfo) -> Notice {
    let name = paste.names.first().map_or("", String::as_str);
    let name = one_line(name, MAX_NAME);
    let what = match paste.names.len() {
        0 | 1 => name,
        count => format!("{name} and {} more", count - 1),
    };
    let from = &paste.from;
    let mut body = format!(
        "You were pasting {what} from {from} when it was interrupted. {}% is here, and \
         the rest can be fetched now.",
        paste.percent()
    );
    if paste.is_old {
        body.push_str(" You have copied something else since.");
    }
    body.push_str("\nAnswer here or in murmur, or run `murmur paste --continue`.");
    Notice {
        news: Some(NewsKind::Paste),
        title: format!("Continue pasting from {from}?"),
        body,
        approval: Some(Subject::Paste),
        asks: true,
    }
}

pub(super) fn problem(failure: &Failure) -> Notice {
    let why = one_line(&failure.why, MAX_PREVIEW);
    let fix = one_line(&failure.fix, MAX_PREVIEW);
    Notice {
        news: Some(NewsKind::of_problem(&failure.code)),
        title: format!("murmur: {}", one_line(&failure.message, MAX_PREVIEW)),
        body: match why.is_empty() {
            true => format!("Fix: {fix}"),
            false => format!("{why}. Fix: {fix}"),
        },
        approval: None,
        asks: false,
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use murmur_core::Timestamp;
    use murmur_proto::{Answer, EntryId};

    use super::*;

    #[test]
    fn what_the_router_says_is_one_line_without_a_room() {
        let id = EntryId {
            author: MachineId([1; 32]),
            sequence: 1,
        };
        let item = Item {
            id,
            machine: "desk".parse().unwrap(),
            timestamp: Timestamp::default(),
            event: Event::Answer(Answer {
                from: "router".parse().unwrap(),
                to: id,
                group: None,
                text: "The shop\nor the office?".into(),
            }),
            state: None,
            reason: None,
            other_human: None,
            by_murmur: false,
            taken_back: false,
            by_guest: None,
        };
        let notice = router(&item).unwrap();
        assert_eq!(notice.news, Some(NewsKind::Answer));
        assert_eq!(
            notice.line(),
            "The router answered you: The shop or the office?"
        );
    }
}
