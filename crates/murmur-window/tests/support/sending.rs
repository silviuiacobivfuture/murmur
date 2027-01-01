//! What the daemon does with a message of the Human.

use murmur_core::{Address, EVERYBODY, Label, Timestamp};
use murmur_proto::{Delivery, EntryId, Event, Item, Message, Reply, Sender, Sent, group_of};

use super::{State, data};

impl State {
    fn agents_in(&self, group: &Label) -> Vec<Address> {
        if group.as_str() == EVERYBODY {
            let machines = self.status.machines.iter();
            let agents = machines.flat_map(|machine| {
                let agents = machine.agents.iter();
                agents.map(|agent| Address {
                    agent: agent.name.clone(),
                    machine: machine.name.clone(),
                })
            });
            return agents.collect();
        }
        let agents = self.status.settings.agents.iter();
        let is_in = |key: &String| group_of(key) == group.as_str();
        let agents = agents.filter(|one| one.project.as_ref().is_some_and(is_in));
        agents.map(|one| one.agent.clone()).collect()
    }

    pub fn send(&mut self, to: &murmur_core::Recipient, text: &str, files: usize) -> Reply {
        let (group, receivers) = match to {
            murmur_core::Recipient::Agent(address) => (None, vec![address.clone()]),
            murmur_core::Recipient::Group(name) => (Some(name.clone()), self.agents_in(name)),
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
                group: group.clone(),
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
                    taken_back: false,
                    by_guest: None,
                },
            );
            messages.push(Sent { id, to, state });
        }
        Reply::Sent { messages }
    }
}
