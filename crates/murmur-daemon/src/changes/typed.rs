//! What somebody typed after `/murmur` in a Claude: it waits like a change, and this machine
//! does it once the Human said yes.

use std::sync::Arc;

use murmur_proto::{Change, NamedChange, Refused};

use crate::{
    DaemonError,
    clients::{By, carry_on},
    house::{House, Room},
    hub::Hub,
    human,
    login::Compared,
    requests::handle,
};

/// Anybody can ask, so the words have to be those of the request, and only what this machine
/// was asked itself can wait.
pub(super) fn check(hub: &Hub, change: &NamedChange) -> Result<(), DaemonError> {
    let Change::Typed { machine, .. } = change else {
        return Ok(());
    };
    match change.request() {
        Some(_) if machine.as_str() == human::own_name(hub) => Ok(()),
        _ => Err(Refused::ChangeUnreadable.into()),
    }
}

/// Exactly what the Human saw. The entry was marked as done before.
pub(super) async fn run(
    house: &Arc<House>,
    room: &Arc<Room>,
    change: &Change,
) -> Result<(), DaemonError> {
    // An update in between could make other words of it.
    let request = change.request().ok_or(Refused::ChangeUnreadable)?;
    // As much as a login, and never what needs a PIN or the password each time.
    let by = By {
        is_page: false,
        is_proven: true,
        gave_pin: false,
        pin: None,
        is_in: true,
        is_agent: false,
        reads: murmur_proto::READS,
        // Nobody looks at it afterwards, so a password in the request logs nobody in.
        compared: Compared::default(),
    };
    let (_, after) = Box::pin(handle(house, room, request, by)).await?;
    carry_on(house, room, after);
    Ok(())
}
