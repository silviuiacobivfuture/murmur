//! Whose word counts, by what is known until now.

use murmur_core::MachineId;
use murmur_proto::EntryId;

use crate::Engine;

impl Engine {
    /// Whether a machine may say where another one belongs. The owner's may for
    /// every machine, others only for those of the same Human.
    pub(crate) fn may_shape(&mut self, author: MachineId, machine: MachineId) -> bool {
        self.note_unsure(machine);
        self.members.is_owners(author) || self.members.same_human(author, machine)
    }

    /// Whether the Human of this machine is behind an entry by `author`.
    pub(crate) fn is_own_word(&mut self, author: MachineId) -> bool {
        self.note_unsure(author);
        self.note_unsure(self.id());
        self.is_same_human(author)
    }

    /// Notes that an entry was judged without knowing whose machine it is about.
    pub(crate) fn note_unsure(&mut self, machine: MachineId) {
        if self.members.human(machine).is_none() {
            self.unsure.insert(machine);
        }
    }

    /// Whether a message arrived here but is no longer known. While the log is
    /// read, it may only not have been read yet.
    pub(super) fn is_gone(&self, message: EntryId) -> bool {
        self.read.is_none()
            && !self.messages.is_known(message)
            && self.versions.seen(message.author) >= message.sequence
    }
}
