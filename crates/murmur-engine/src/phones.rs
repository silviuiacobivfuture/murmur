//! The phones of this Human, which every machine of theirs that serves the page
//! has to know.

use murmur_core::{Label, MachineId};
use murmur_proto::{Event, PhoneId};

use crate::{Engine, EngineError, members::Moment};

/// Derived from the log. `Engine::scan` begins with an empty one.
#[derive(Debug, Default)]
pub(crate) struct Phones {}

/// A pass that this machine may redeem. Whether it did already is known only
/// here, and kept by the daemon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnownPass {
    pub phone: PhoneId,
    /// It pairs a new phone, which may have no name yet.
    pub pairs: bool,
    /// When it arrived here, for its own clock.
    pub since: u64,
}

impl Phones {
    /// Notes an entry that counts. Removing a phone is final: a name for it has
    /// no effect any more, whichever of the two came first, and its passes are
    /// worth nothing.
    pub(crate) fn learn(&mut self, at: Moment, event: &Event, is_own: bool, received: u64) {
        let _ = (at, event, is_own, received);
    }
}

impl Engine {
    /// Phones that are paired, by name.
    pub fn phones(&self) -> Vec<(PhoneId, Label)> {
        Vec::new()
    }

    pub fn is_phone_removed(&self, phone: PhoneId) -> bool {
        let _ = phone;
        false
    }

    /// Names a phone, or removes it with `None`.
    pub fn set_phone(
        &mut self,
        phone: PhoneId,
        name: Option<Label>,
        now: u64,
    ) -> Result<(), EngineError> {
        let _ = (phone, name, now);
        Err(EngineError::Unfinished)
    }

    /// Records the hash of a code that lets a phone in on `machine`.
    pub fn give_pass(
        &mut self,
        phone: PhoneId,
        machine: MachineId,
        hash: [u8; 32],
        pairs: bool,
        now: u64,
    ) -> Result<(), EngineError> {
        let _ = (phone, machine, hash, pairs, now);
        Err(EngineError::Unfinished)
    }

    /// The pass for this machine with this hash, unless its phone was removed.
    pub fn find_pass(&self, hash: &[u8; 32]) -> Option<KnownPass> {
        let _ = hash;
        None
    }
}
