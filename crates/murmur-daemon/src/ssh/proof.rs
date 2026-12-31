//! Whether the Human is behind a request. This is the only place that decides it for
//! SSH, for requests from this machine and from others alike. Today the PIN of the
//! room shows it.
//!
//! The machine that is to be opened checks the PIN itself. One that somebody took is
//! still a member until the Human removes it, but it does not know the PIN.

use murmur_pair::{Attempts, PairError, check_pin};
use murmur_proto::{Secret, SshProblem};

use crate::{
    DaemonError,
    clients::By,
    guard::{self, StoredPin},
    hub::Hub,
};

/// Apart from those of the Human here, so that another machine cannot use them up.
const ATTEMPTS: &str = "ssh_pin_attempts";

pub(super) enum Shown<'a> {
    /// Over a connection of this machine.
    Here(&'a By),
    /// By another machine of this Human.
    Far(Secret),
}

/// Fails unless the Human is behind it.
pub(super) async fn check(hub: &Hub, shown: Shown<'_>) -> Result<(), DaemonError> {
    let (_, hash) = mark(hub)?;
    let hash = hash.ok_or(SshProblem::NoPin)?;
    match shown {
        Shown::Here(by) if by.gave_pin => Ok(()),
        Shown::Here(_) => Err(DaemonError::Locked),
        Shown::Far(pin) => is_pin(hub, pin, hash).await,
    }
}

/// What this machine shows to another one, which then checks it.
pub(super) fn carried(hub: &Hub, by: &By) -> Result<Secret, DaemonError> {
    mark(hub)?.1.ok_or(SshProblem::NoPin)?;
    let pin = by.pin.clone().filter(|_| by.gave_pin);
    pin.ok_or(DaemonError::Locked)
}

/// Stands for how the Human shows it now. If it is another one later, somebody has to
/// show that they knew the one of before.
pub(super) fn mark(hub: &Hub) -> Result<StoredPin, DaemonError> {
    hub.with(|active| guard::stored_pin(&active.engine))
}

pub(super) async fn knew(
    hub: &Hub,
    before: StoredPin,
    pin: Option<Secret>,
) -> Result<bool, DaemonError> {
    let (Some(hash), Some(pin)) = (before.1, pin) else {
        return Ok(false);
    };
    is_pin(hub, pin, hash).await.map(|()| true)
}

async fn is_pin(hub: &Hub, pin: Secret, hash: Vec<u8>) -> Result<(), DaemonError> {
    let explain = |error| match error {
        DaemonError::Pair(PairError::WrongPin) => SshProblem::WrongPin.into(),
        DaemonError::Pair(PairError::Throttled { retry_after_secs }) => {
            SshProblem::PinWait(format!("it is possible again in {retry_after_secs} s")).into()
        }
        error => error,
    };
    guard::attempt(hub, ATTEMPTS).map_err(explain)?;
    let checked = guard::blocking(move || check_pin(&pin.0, &hash)).await;
    checked.map_err(explain)?;
    guard::keep(hub, ATTEMPTS, &Attempts::default())
}
