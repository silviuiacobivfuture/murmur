//! Writes messages again that their receiver lost while it had an older version.
//!
//! A machine cannot tell what is in an entry of a newer version. It may delete
//! such entries when there are many, and may keep them from another Human, who
//! then only learns that there was one. The receiver has the place of the entry in
//! that case, and never says what became of the message.

use murmur_core::{MachineId, VersionVector};
use murmur_proto::{Delivery, EntryId, Event, Reason, decode};

use crate::{Engine, EngineError, versions::read_event};

impl Engine {
    /// `known`: what the receiver has, as it said itself. To be called a while
    /// after both have the same version, since a machine that has the message says
    /// at once that it does. The old one is closed first, so it can never arrive
    /// twice. Returns how many were written again.
    pub fn send_lost_again(
        &mut self,
        receiver: MachineId,
        known: &VersionVector,
        now: u64,
    ) -> Result<usize, EngineError> {
        let own = self.id();
        // Its report may still be on its way.
        let is_heard = self.versions.seen(receiver) >= known.seen(receiver);
        if !is_heard || self.agreed_at(receiver).is_none() {
            return Ok(0);
        }
        let open = self.messages.open().filter(|(id, message, state)| {
            *state == Delivery::Queued
                && id.author == own
                && message.machine == receiver
                && known.seen(own) >= id.sequence
        });
        let open: Vec<_> = open.map(|(id, message, _)| (id, message.clone())).collect();
        let mut lost = Vec::new();
        for (id, message) in open {
            if self.was_later(id)? {
                lost.push((id, message, self.reason_for(id)));
            }
        }
        if lost.is_empty() {
            return Ok(0);
        }
        self.transact(now, |engine| {
            let count = lost.len();
            for (id, message, reason) in lost {
                engine.progress(id, Delivery::Expired, now)?;
                if let Some(reason) = reason.filter(|reason| *reason != Reason::default()) {
                    engine.explain_next(reason, now)?;
                }
                engine.record(Event::Message(message), now)?;
            }
            Ok(count)
        })
    }

    /// Whether a message was written to wait for a version. Any other one was
    /// readable for every machine.
    fn was_later(&self, id: EntryId) -> Result<bool, EngineError> {
        let stored = self.store.shown(id.author, id.sequence)?;
        let Some(stored) = stored else {
            return Ok(false);
        };
        let is_later = matches!(decode(&stored.entry.body), Ok(Event::Later { .. }));
        Ok(is_later && read_event(&stored.entry.body).is_some())
    }
}
