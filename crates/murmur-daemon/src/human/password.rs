//! The password of the Human, as it was proven on this machine. The shared one can be
//! replaced by any machine of the Human, also by one that somebody took, so it proves
//! nothing. The group of the own machines keeps it for all rooms, see `own`; until there
//! is one, the room does.

use murmur_engine::Engine;
use murmur_proto::{Area, Knows, ProofProblem};

use super::own_name;
use crate::{DaemonError, hub::Hub, own, shared};

/// Its verifier, or `None` where nobody showed the password. Not shared.
const PROVEN: &str = "password_proven";

pub(crate) fn proven(engine: &Engine) -> Result<Option<Vec<u8>>, DaemonError> {
    let kept = shared::load::<Option<Vec<u8>>>(engine, PROVEN)?;
    Ok(kept.and_then(|(_, verifier)| verifier))
}

/// The one that counts in a room of this machine.
pub(crate) fn proven_for(hub: &Hub) -> Result<Option<Vec<u8>>, DaemonError> {
    let keeper = own::keeper(hub);
    let hub = keeper.as_deref().unwrap_or(hub);
    hub.with(|active| proven(&active.engine))
}

/// Only for a password that somebody showed on this machine, or for `None`.
pub(crate) fn keep_password(
    engine: &Engine,
    verifier: Option<&Vec<u8>>,
) -> Result<(), DaemonError> {
    shared::save_here(engine, PROVEN, &verifier)
}

/// What to say when the password would be needed.
pub(super) fn missing(hub: &Hub, area: Area) -> Result<ProofProblem, DaemonError> {
    let name = own_name(hub);
    Ok(match proven_for(hub)?.is_some() {
        true => ProofProblem::Password(name),
        false => ProofProblem::OnlyThere(name, area),
    })
}

/// Where the wrong ones from other machines are counted. Each secret has its own
/// counter, or somebody who knows one could guess the other without a limit.
pub(super) fn counter(knows: Knows, area: Area) -> &'static str {
    match (knows, area) {
        (Knows::Password, _) => "far_password_attempts",
        (_, Area::Ssh) => "far_ssh_pin_attempts",
        (_, Area::Starts) => "far_start_pin_attempts",
        (_, Area::Control) => "far_control_pin_attempts",
    }
}
