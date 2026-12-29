//! What the daemon does with a message of the Human.

use murmur_core::Timestamp;
use murmur_proto::{Delivery, EntryId, Event, Item, Message, Reply, Sender, Sent};

use super::{State, data};

impl State {
    pub fn send(&mut self, to: &murmur_core::Recipient, text: &str, files: usize) -> Reply {
        let (team, receivers) = match to {
            murmur_core::Recipient::Agent(address) => (None, vec![address.clone()]),
            murmur_core::Recipient::Team(name) => {
                let team = self.status.teams.iter().find(|team| team.name == *name);
                (
                    Some(name.clone()),
                    team.map_or(vec![], |team| team.members.clone()),
                )
            }
        };
        let mut messages = Vec::new();
        for to in receivers {
            let id = EntryId {
                author: data::DESK,
                sequence: 1_000_000 + self.history.len() as u64,
            };
            let machine = self.status.machines.iter().find(|m| m.name == to.machine);
            let online = machine.is_some_and(|machine| machine.online);
            let state = if online {
                Delivery::Delivered
            } else {
                Delivery::Queued
            };
            let message = Message {
                from: Sender::User,
                to: to.clone(),
                machine: machine.map_or(data::LAPTOP, |machine| machine.id),
                team: team.clone(),
                text: text.into(),
                attachments: vec![data::file("attached.txt", 2_048); files],
                reply_to: None,
                hops: 0,
            };
            self.history.insert(
                0,
                Item {
                    id,
                    machine: "desk".parse().unwrap(),
                    timestamp: Timestamp {
                        millis: data::now(),
                        counter: self.history.len() as u32,
                    },
                    event: Event::Message(message),
                    state: Some(state),
                    reason: None,
                    other_human: None,
                    by_murmur: false,
                },
            );
            messages.push(Sent { id, to, state });
        }
        Reply::Sent { messages }
    }
}
