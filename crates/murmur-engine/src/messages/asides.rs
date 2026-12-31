//! Messages to subagents, which are kept apart from those to agents.

use murmur_core::Timestamp;
use murmur_proto::{Delivery, EntryId, Message};

use super::Messages;

impl Messages {
    /// As `add`, for a message to a subagent.
    pub(crate) fn add_aside(
        &mut self,
        id: EntryId,
        written: Timestamp,
        (message, subagent): (Message, String),
        since: u64,
        given_up: bool,
    ) {
        self.asides.insert(id, subagent);
        self.add(id, written, message, since, given_up, false);
        self.close_asides();
    }

    /// Forgets for which subagent a message was once that does not matter any more.
    pub(super) fn close_asides(&mut self) {
        let open = &self.open;
        self.asides.retain(|id, _| open.contains_key(id));
    }

    /// Those for subagents, with the ID of each.
    pub(crate) fn open_asides(
        &self,
    ) -> impl Iterator<Item = (EntryId, &Message, Delivery, &String)> {
        self.asides.iter().filter_map(|(id, subagent)| {
            let state = self.tracked.get(id)?.state();
            Some((*id, &self.open.get(id)?.message, state, subagent))
        })
    }

    pub(crate) fn is_aside(&self, id: EntryId) -> bool {
        self.asides.contains_key(&id)
    }
}
