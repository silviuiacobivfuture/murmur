//! Agents that were removed from the room, of whom only the messages are left: they
//! can be read, and nothing can be written there.

use murmur_core::{Address, Recipient};
use murmur_proto::{Delivery, EntryId, Event, Item};

use crate::{app::App, model::Model};

/// Why nothing can be written in a chat.
pub struct Closed {
    pub reason: String,
    pub help: Option<&'static str>,
}

impl Model {
    /// Whether somebody is not in the room any more, as far as its machine told.
    pub fn is_gone(&self, with: &Recipient) -> bool {
        let status = self.status.as_ref();
        status.is_some_and(|status| status.is_gone(with))
    }

    /// Whether there are only messages left of somebody.
    pub fn is_removed(&self, with: &Recipient) -> bool {
        self.is_gone(with) && self.sorted.thread(with).is_some()
    }

    /// Whether a message was rejected because its agent was removed, and neither a
    /// person nor a policy did it. The machine of an agent notes first that it removes
    /// it, and then rejects what the agent has not read. Without both notes this is
    /// not known, and nothing is said.
    pub fn was_removed_before(&self, message: EntryId, to: &Address) -> bool {
        if !self.is_gone(&Recipient::Agent(to.clone())) {
            return false;
        }
        let removes = |item: &Item| match &item.event {
            Event::AgentDismissed { machine, agent } => {
                *machine == item.id.author && *agent == to.agent && item.machine == to.machine
            }
            _ => false,
        };
        let mut rejected = None;
        for item in self.history.oldest_first().rev() {
            match &item.event {
                Event::Progress {
                    message: of,
                    state: Delivery::Rejected,
                } if *of == message => rejected = Some(item.id.author),
                // The newest one counts, since the name can have had other agents.
                _ if removes(item) => return rejected == Some(item.id.author),
                _ => {}
            }
        }
        false
    }
}

impl App {
    /// Why nothing can be written to somebody any more.
    pub(crate) fn closed_chat(&self, with: &Recipient) -> Option<Closed> {
        if !self.model.is_gone(with) {
            return None;
        }
        let name = self.model.title_of(with);
        let end = "You can read the chat, but you cannot write to it.";
        Some(match with {
            Recipient::Agent(_) => Closed {
                reason: format!("{name} was removed from this room. {end}"),
                help: Some("To write to it again, type /murmur in its Claude."),
            },
            Recipient::Group(_) => Closed {
                reason: format!("The group {name} is not there any more. {end}"),
                help: None,
            },
        })
    }

    /// Says why, if somebody cannot be written to. Returns whether that is so.
    pub(crate) fn tell_closed(&mut self, with: &Recipient) -> bool {
        let Some(closed) = self.closed_chat(with) else {
            return false;
        };
        self.talk.focus = false;
        self.notices.refused(closed.reason);
        true
    }
}
