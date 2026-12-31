//! Whether the Human decides this. All requests about starting agents ask here, and
//! nowhere else, so that another proof than the PIN changes only this file.

use murmur_proto::Secret;

use super::begin::require_pin;
use crate::{DaemonError, clients::By, guard, house::House, hub::Hub};

/// What shows that it is the Human.
pub(super) enum Proof<'a> {
    /// A client of this machine, which may have shown the PIN before.
    Client(&'a By),
    /// Another machine of the same Human, which looked at the proof itself.
    OwnMachine,
    /// It came with the request, and is looked at where the request is done.
    Later,
    /// It is looked at here and now.
    Given(Secret),
}

/// Refuses it without proof, and in a room where nothing can be proven.
pub(super) async fn human_decides(
    house: &House,
    hub: &Hub,
    proof: Proof<'_>,
) -> Result<(), DaemonError> {
    hub.with(|active| require_pin(&active.engine))?;
    match proof {
        Proof::Client(by) if !by.gave_pin => Err(DaemonError::Locked),
        Proof::Client(_) | Proof::OwnMachine | Proof::Later => Ok(()),
        Proof::Given(pin) => guard::unlock(house, hub, Some(pin)).await.map(|_| ()),
    }
}
