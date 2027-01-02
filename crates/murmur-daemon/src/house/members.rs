//! Who may connect to a room.

use murmur_core::MachineId;
use murmur_net::Members;

use crate::hub::Hub;

/// Lets the endpoint ask about membership.
pub(super) struct Membership(pub(super) std::sync::Weak<Hub>);

impl Members for Membership {
    fn contains(&self, machine: &MachineId) -> bool {
        self.0.upgrade().is_some_and(|hub| hub.trusts(*machine))
    }
}
