//! Messages that the Human took back. That counts like giving up on them, so if the
//! agent got one first, it stays delivered.

use murmur_proto::{Delivery, EntryId};

use super::{MAX_EARLY, Messages};

impl Messages {
    /// It can come before the message, if another machine wrote it.
    pub(crate) fn take_back(&mut self, id: EntryId) {
        match self.tracked.get_mut(&id) {
            Some(tracked) => {
                tracked.given_up = true;
                self.taken_back.insert(id);
                self.open.remove(&id);
                self.asides.remove(&id);
            }
            None if self.reading || self.taken_back.len() < MAX_EARLY => {
                self.taken_back.insert(id);
            }
            None => {}
        }
    }

    pub(crate) fn is_taken_back(&self, id: EntryId) -> bool {
        self.taken_back.contains(&id) && self.state(id) == Some(Delivery::Expired)
    }
}
