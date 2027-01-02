//! Whether the Human waits for the lead. And what versions before 0.9 wrote about the
//! machine that serves the page: it is read once after the update, and nobody writes it
//! any more.
//!
//! Entries are noted in whatever order they arrive.

use std::collections::{BTreeMap, BTreeSet};

use murmur_core::{Label, MachineId, Timestamp};
use murmur_proto::{EntryId, Event};

use crate::{Engine, EngineError, members::Moment};

/// Derived from the log. `Engine::scan` begins with an empty one.
#[derive(Debug, Default)]
pub(crate) struct Roles {
    /// Before 0.9: whether there is a page, and on which machine.
    page: Option<(Moment, (bool, MachineId))>,
    /// Before 0.9: when each request to move a role arrived here.
    asked: BTreeMap<EntryId, u64>,
    closed: BTreeSet<EntryId>,
    /// By the choice of lead that the Human waits for: when they last
    /// said so, and when that arrived here.
    waits: BTreeMap<EntryId, (Moment, u64)>,
}

impl Roles {
    /// Notes an entry that counts. `is_own` says whether its author belongs to
    /// the Human of this machine; anything else has no effect here.
    pub(crate) fn learn(&mut self, at: Moment, event: &Event, is_own: bool, received: u64) {
        // A choice from the end of time could never be replaced.
        if !is_own || at.0.millis == u64::MAX {
            return;
        }
        let (_, author, sequence) = at;
        match event {
            Event::Main { page, main, .. } => {
                if self.page.is_none_or(|(known, _)| known < at) {
                    self.page = Some((at, (*page, *main)));
                }
            }
            Event::RoleAsked { .. } => {
                self.asked.insert(EntryId { author, sequence }, received);
            }
            Event::RoleClosed { request, .. } => {
                self.closed.insert(*request);
            }
            Event::LeadWait { chosen } => {
                let wait = (at, received);
                let held = self.waits.entry(*chosen).or_insert(wait);
                if held.0 < at {
                    *held = wait;
                }
            }
            _ => {}
        }
    }
}

impl Engine {
    /// What the Human chose before 0.9: whether there is a page, and which machine serves
    /// it. That one may have left the room.
    pub fn old_page(&self) -> Option<(bool, MachineId)> {
        let (_, choice) = self.roles.page?;
        // The machines of other Humans serve a page only among their own.
        self.is_same_human(choice.1).then_some(choice)
    }

    /// Whether a request to move a role, from before 0.9, arrived since then and was not
    /// closed.
    pub fn asked_for_role(&self, since: u64) -> bool {
        let Roles { asked, closed, .. } = &self.roles;
        let mut asked = asked.iter();
        asked.any(|(id, at)| *at >= since && !closed.contains(id))
    }

    /// When the Human wanted to wait for the lead of `chosen`.
    pub(crate) fn wait_for(&self, chosen: EntryId) -> Option<(Timestamp, u64)> {
        let ((at, ..), received) = self.roles.waits.get(&chosen)?;
        Some((*at, *received))
    }

    /// Whether a machine is in the room and belongs to this Human.
    pub fn is_own_member(&self, machine: MachineId) -> bool {
        self.members.contains(machine) && self.is_same_human(machine)
    }

    /// The name of such a machine.
    pub(crate) fn require_own_member(&self, machine: MachineId) -> Result<Label, EngineError> {
        self.require_same_human(machine)?;
        let name = self.members.name(machine).ok_or(EngineError::Internal)?;
        if self.members.contains(machine) {
            Ok(name)
        } else {
            Err(EngineError::UnknownMachine(name))
        }
    }
}
