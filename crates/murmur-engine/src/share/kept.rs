//! What is known of access for other people, as the log says it.

use std::collections::BTreeMap;

use murmur_core::{MachineId, Timestamp};
use murmur_proto::{EntryId, GuestAct, HumanId, Packed, Share};

use crate::members::Moment;

/// `None` is the owner of the room.
pub(super) type Human = Option<HumanId>;
/// Who gave it, and who got it.
pub(super) type Between = (Human, Human);

#[derive(Debug, Default)]
pub(crate) struct Shares {
    pub(super) given: BTreeMap<Between, (Moment, Option<Share>)>,
    /// What guests wrote, and who of them.
    pub(super) written: BTreeMap<EntryId, Human>,
    /// What they had done, oldest first.
    pub(super) done: BTreeMap<(Timestamp, EntryId), (MachineId, Human, Packed<GuestAct>)>,
}

/// So many are kept for the list. The log has its own limits.
const MAX_DONE: usize = 500;

impl Shares {
    pub(crate) fn learn(&mut self, at: Moment, between: Between, share: Option<&Packed<Share>>) {
        if self.given.get(&between).is_none_or(|(held, _)| *held < at) {
            // Nobody gets more than what this version understands.
            let share = share.and_then(|share| share.read().ok());
            self.given.insert(between, (at, share));
        }
    }

    /// A machine can say this only of what it wrote itself. `is_own` is whether it belongs
    /// to this Human. Otherwise a guest could fill the list, so that their acts leave it.
    pub(crate) fn did(
        &mut self,
        (said, at, is_own): (EntryId, Timestamp, bool),
        who: Human,
        act: &Packed<GuestAct>,
        entry: Option<EntryId>,
    ) {
        if is_own {
            self.done
                .insert((at, said), (said.author, who, act.clone()));
        }
        if self.done.len() > MAX_DONE {
            self.done.pop_first();
        }
        if let Some(entry) = entry.filter(|entry| entry.author == said.author) {
            self.written.insert(entry, who);
        }
    }

    pub(crate) fn forget(&mut self, id: EntryId) {
        self.written.remove(&id);
    }
}
