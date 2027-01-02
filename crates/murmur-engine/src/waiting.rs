//! Messages that no agent has yet, and who waits for an answer to them.

use murmur_core::{Address, MachineId, Range};
use murmur_proto::{Delivery, EntryId, Event, Item, Message, Sender};

use crate::{Engine, EngineError, read_event};

/// A message that its agent does not have yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Waiting {
    /// By its name now, as far as it is known here.
    pub to: Address,
    /// The machine of that agent.
    pub machine: MachineId,
    /// The agent that wrote it. `None` for a Human.
    pub from: Option<Address>,
    /// That Human is the one of this machine.
    pub is_own: bool,
    /// When this machine first had it, in Unix milliseconds.
    pub since: u64,
    pub state: Delivery,
}

impl Engine {
    /// Messages on their way to agents, oldest first.
    pub fn waiting(&self) -> Vec<Waiting> {
        let open = self.messages.open_since();
        let found = open.filter_map(|(id, message, state, since)| {
            let mut to = message.to.clone();
            to.machine = self.last_name(message.machine)?;
            if message.machine == self.id() {
                to.agent = self.agents.present_name(&to.agent)?;
            }
            Some(Waiting {
                to,
                machine: message.machine,
                from: self.writer(id, message),
                is_own: self.is_same_human(id.author),
                since,
                state,
            })
        });
        let mut found: Vec<_> = found.collect();
        found.sort_by_key(|one| one.since);
        found
    }

    fn writer(&self, id: EntryId, message: &Message) -> Option<Address> {
        let Sender::Agent(agent) = &message.from else {
            return None;
        };
        Some(Address {
            agent: agent.clone(),
            machine: self.last_name(id.author)?,
        })
    }

    /// What this machine wrote after that entry, with the number of each. Without what
    /// this version cannot read.
    pub fn own_events(
        &self,
        after: u64,
        limit: usize,
    ) -> Result<(u64, Vec<(EntryId, Event)>), EngineError> {
        let author = self.id();
        let range = Range {
            author,
            first: after + 1,
            last: self.versions().seen(author),
        };
        if range.first > range.last {
            return Ok((after, Vec::new()));
        }
        let entries = self.store.entries(range, limit)?;
        let last = entries.last().map_or(range.last, |last| last.sequence);
        let events = entries.iter().filter_map(|entry| {
            let sequence = entry.sequence;
            Some((EntryId { author, sequence }, read_event(&entry.body)?))
        });
        Ok((last, events.collect()))
    }

    /// One entry as screens show it. `None` if it is gone.
    pub fn shown(&self, id: EntryId) -> Option<Item> {
        self.items(vec![id]).ok()?.pop()
    }
}
