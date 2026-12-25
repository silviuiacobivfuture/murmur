//! What a notification says. Text from other machines is cleaned here.

use std::collections::HashMap;

use murmur_core::{Address, Label, MachineId, Popups};
use murmur_proto::{Direction, EntryId, Event, Failure, Item, Moving, Sender, Status, Transfer};

use crate::text::one_line;

const MAX_NAME: usize = 60;
const MAX_PREVIEW: usize = 200;
/// Without it, a question looks like a message that has already arrived.
fn how_to_answer(popups: Popups) -> &'static str {
    match popups {
        Popups::Buttons => "\nNot delivered yet. Allow or deny it here or in murmur.",
        _ => "\nNot delivered yet. Click to answer it in murmur.",
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Notice {
    pub title: String,
    pub body: String,
    /// Set if the Human can answer it with Allow or Deny.
    pub approval: Option<EntryId>,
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
        let machines = status.machines.iter();
        Self {
            titles: agents.filter(|(_, title)| !title.is_empty()).collect(),
            machines: machines.map(|m| (m.id, m.name.clone())).collect(),
        }
    }

    /// The title, or the name if there is none.
    fn of<'a>(&'a self, address: &'a Address) -> &'a str {
        self.titles
            .get(address)
            .map_or(address.agent.as_str(), String::as_str)
    }
}

/// Names the receiver as well, because every machine in the session is asked.
/// `None` if the item is not a message.
pub(super) fn approval(item: &Item, titles: &Titles, popups: Popups) -> Option<Notice> {
    let Event::Message(message) = &item.event else {
        return None;
    };
    // The machine is always named, since a title can claim to be anyone.
    let sender = match &message.from {
        Sender::User => format!("You on {}", item.machine),
        Sender::Agent(agent) => {
            let address = Address {
                agent: agent.clone(),
                machine: item.machine.clone(),
            };
            format!("{} on {}", titles.of(&address), item.machine)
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
        title: format!(
            "Allow {sender} to message {} on {}?",
            titles.of(&to),
            to.machine
        ),
        body: body.trim_start().to_owned(),
        approval: Some(item.id),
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
        title: format!("{} on {} asks you", titles.of(&from), item.machine),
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
        title: format!("{} on {} answered you", titles.of(&from), item.machine),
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
    let body = if transfer.failed {
        "Run `murmur status` to see if that machine is online.".into()
    } else {
        String::new()
    };
    Some(Notice {
        title,
        body,
        approval: None,
        asks: false,
    })
}

pub(super) fn problem(failure: &Failure) -> Notice {
    let fix = one_line(&failure.fix, MAX_PREVIEW);
    Notice {
        title: format!("murmur: {}", one_line(&failure.message, MAX_PREVIEW)),
        body: format!("Fix: {fix}"),
        approval: None,
        asks: false,
    }
}
