//! What this machine knows about the versions of the others, for whoever shows it.

use murmur_core::{MachineId, Timestamp};
use murmur_proto::Delivery;

use super::Standing;
use crate::Engine;

impl Engine {
    /// What another machine said last. Empty if it is too old to say, `None` if
    /// it was not heard yet.
    pub fn version_of(&self, machine: MachineId) -> Option<&str> {
        let heard = self.releases.heard(machine)?;
        Some(&heard.version)
    }

    /// Which version another machine had before that one, as far as it is known.
    pub fn version_before(&self, machine: MachineId) -> Option<&str> {
        let heard = self.releases.heard(machine)?;
        Some(&heard.before)
    }

    /// Empty if this machine was opened without one.
    pub fn own_version(&self) -> &str {
        &self.releases.own
    }

    pub fn own_version_before(&self) -> Option<&str> {
        Some(&*self.releases.before).filter(|before| !before.is_empty())
    }

    /// Whether another machine is known to have another version than this one.
    pub fn has_other_version(&self, machine: MachineId) -> bool {
        machine != self.id() && self.releases.standing(machine) == Standing::Other
    }

    /// Whether this machine heard itself that the other one has its version.
    pub(super) fn is_sure_of(&self, machine: MachineId) -> bool {
        let heard = self.releases.heard(machine);
        let version = heard.map(|heard| heard.version.as_str());
        machine == self.id() || self.releases.compare(version) == Standing::Same
    }

    /// Since when a machine is known to have this version, if it is.
    pub(crate) fn agreed_at(&self, machine: MachineId) -> Option<u64> {
        let heard = self.releases.heard(machine)?;
        (heard.version == self.releases.own).then_some(heard.agreed)
    }

    /// How much waits until this and the other machine have the same version, on
    /// its way to it or from it.
    pub fn waiting_for_version(&self, machine: MachineId) -> u32 {
        if !self.has_other_version(machine) {
            return 0;
        }
        let messages = self.messages.all_open().filter(|(id, message, state)| {
            *state == Delivery::Queued
                && (message.machine == machine
                    || (id.author == machine && message.machine == self.id()))
        });
        let held = self.releases.held.count.get(&machine).copied();
        let messages = u32::try_from(messages.count()).unwrap_or(u32::MAX);
        messages.saturating_add(held.unwrap_or(0))
    }

    /// The latest clip by a machine with another version. It cannot be pasted
    /// here yet.
    pub fn held_clip(&self) -> Option<(Timestamp, MachineId)> {
        self.releases.held.clip
    }
}
