//! Where every message is on its way.
//!
//! The receiving machine reports how far a message got. Its sender may give up
//! on it, and so does everyone once the receiving machine is removed. A final
//! report by the receiver beats giving up, in whichever order they arrive.

use std::collections::{BTreeMap, HashMap};

use murmur_core::{Clock, MachineId};
use murmur_proto::{Delivery, EntryId, Message};

use crate::members::Moment;

/// Messages wait this long for their agent, then expire.
pub const MESSAGE_LIFETIME_MILLIS: u64 = 7 * 24 * 60 * 60 * 1000;
/// Reports about messages that have not arrived. They normally follow at once.
const MAX_EARLY: usize = 10_000;

#[derive(Debug)]
pub(crate) struct Open {
    pub(crate) message: Message,
    /// When this machine first had it.
    pub(crate) since: u64,
}

#[derive(Debug)]
struct Tracked {
    receiver: MachineId,
    hops: u8,
    reported: Delivery,
    given_up: bool,
}

impl Tracked {
    fn state(&self) -> Delivery {
        if self.given_up && !self.reported.is_final() {
            Delivery::Expired
        } else {
            self.reported
        }
    }
}

/// Holds only messages that still have a body, so it is as large as the history.
#[derive(Debug, Default)]
pub(crate) struct Messages {
    /// Those that have not reached a final state.
    open: BTreeMap<EntryId, Open>,
    tracked: HashMap<EntryId, Tracked>,
    /// Reports about messages that have not arrived here yet.
    early: BTreeMap<(EntryId, MachineId), Delivery>,
    /// The earliest answer to each approval request.
    decisions: BTreeMap<EntryId, (Moment, bool)>,
}

impl Messages {
    pub(crate) fn add(&mut self, id: EntryId, message: Message, since: u64, given_up: bool) {
        let early = self.early.remove(&(id, message.machine));
        let tracked = Tracked {
            receiver: message.machine,
            hops: message.hops,
            reported: early.unwrap_or(Delivery::Queued),
            given_up,
        };
        if !tracked.state().is_final() {
            self.open.insert(id, Open { message, since });
        }
        self.tracked.insert(id, tracked);
    }

    pub(crate) fn report(&mut self, author: MachineId, id: EntryId, state: Delivery) {
        let Some(tracked) = self.tracked.get_mut(&id) else {
            if self.early.len() < MAX_EARLY {
                let early = self.early.entry((id, author)).or_insert(state);
                if !early.is_final() {
                    *early = state;
                }
            }
            return;
        };
        if author == tracked.receiver {
            if !tracked.reported.is_final() {
                tracked.reported = state;
            }
        } else if author == id.author && state == Delivery::Expired {
            tracked.given_up = true;
        }
        if tracked.state().is_final() {
            self.open.remove(&id);
        }
    }

    /// Closes everything that waits for a machine that was removed.
    pub(crate) fn give_up_on(&mut self, machine: MachineId) {
        let tracked = &mut self.tracked;
        self.open.retain(|id, open| {
            let waits = open.message.machine == machine;
            if waits && let Some(tracked) = tracked.get_mut(id) {
                tracked.given_up = true;
            }
            !waits
        });
    }

    /// Messages from or to `own` that waited too long.
    pub(crate) fn overdue(&mut self, own: MachineId, now: u64) -> Vec<EntryId> {
        let mut overdue = Vec::new();
        for (id, open) in &mut self.open {
            // It arrived while this machine's clock was ahead.
            if open.since > now.saturating_add(Clock::MAX_SKEW_MILLIS) {
                open.since = now;
            }
            let is_ours = id.author == own || open.message.machine == own;
            if is_ours && now.saturating_sub(open.since) >= MESSAGE_LIFETIME_MILLIS {
                overdue.push(*id);
            }
        }
        overdue
    }

    pub(crate) fn forget(&mut self, id: EntryId) {
        self.open.remove(&id);
        self.tracked.remove(&id);
        self.decisions.remove(&id);
    }

    /// Drops what is known only about messages for which `is_gone` holds.
    pub(crate) fn forget_leftovers(&mut self, is_gone: impl Fn(EntryId) -> bool) {
        let tracked = &self.tracked;
        self.early.retain(|(id, _), _| !is_gone(*id));
        self.decisions
            .retain(|id, _| tracked.contains_key(id) || !is_gone(*id));
    }

    pub(crate) fn is_known(&self, id: EntryId) -> bool {
        self.tracked.contains_key(&id)
    }

    pub(crate) fn is_open(&self, id: EntryId) -> bool {
        self.open.contains_key(&id)
    }

    pub(crate) fn open(&self) -> impl Iterator<Item = (EntryId, &Message, Delivery)> {
        self.open.iter().filter_map(|(id, open)| {
            let state = self.tracked.get(id)?.state();
            Some((*id, &open.message, state))
        })
    }

    pub(crate) fn open_message(&self, id: EntryId) -> Option<&Message> {
        self.open.get(&id).map(|open| &open.message)
    }

    pub(crate) fn state(&self, id: EntryId) -> Option<Delivery> {
        self.tracked.get(&id).map(Tracked::state)
    }

    /// The hop count of a message to `receiver` that was not reported as
    /// finished. It may have expired since the agent was given it.
    pub(crate) fn unfinished_hops(&self, id: EntryId, receiver: MachineId) -> Option<u8> {
        let tracked = self.tracked.get(&id)?;
        (tracked.receiver == receiver && !tracked.reported.is_final()).then_some(tracked.hops)
    }

    pub(crate) fn decide(&mut self, id: EntryId, at: Moment, allow: bool) {
        if !self.tracked.contains_key(&id) && self.decisions.len() >= MAX_EARLY {
            return;
        }
        let decision = self.decisions.entry(id).or_insert((at, allow));
        if at < decision.0 {
            *decision = (at, allow);
        }
    }

    pub(crate) fn decision(&self, id: EntryId) -> Option<bool> {
        self.decisions.get(&id).map(|(_, allow)| *allow)
    }
}
