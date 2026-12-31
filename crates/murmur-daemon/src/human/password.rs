//! The password of the room, as it was proven on this machine. The shared one can be
//! replaced by any machine of the Human, also by one that somebody took, so it proves
//! nothing.

use murmur_engine::Engine;
use murmur_pair::Verifier;
use murmur_proto::{Area, Knows, PeerAsked, ProofProblem, Secret};

use super::{Proven, far, own_name};
use crate::{
    DaemonError, guard,
    hub::{Hub, lock},
    shared::{self, PASSWORD},
};

/// Its verifier, or `None` where nobody showed the password. Not shared.
const PROVEN: &str = "password_proven";

pub(super) fn proven(engine: &Engine) -> Result<Option<Vec<u8>>, DaemonError> {
    let kept = shared::load::<Option<Vec<u8>>>(engine, PROVEN)?;
    Ok(kept.and_then(|(_, verifier)| verifier))
}

/// Only for a password that somebody showed on this machine, or for `None`.
pub(crate) fn keep_password(
    engine: &Engine,
    verifier: Option<&Vec<u8>>,
) -> Result<(), DaemonError> {
    shared::save_here(engine, PROVEN, &verifier)
}

/// Once, for a room from before this machine kept one: the password of that moment.
pub(crate) fn keep_present(hub: &Hub) -> Result<(), DaemonError> {
    if !hub.is_in_room() {
        return Ok(());
    }
    let is_unproven = guard::is_unproven(hub)?;
    hub.with(|active| {
        let engine = &active.engine;
        if engine.setting(PROVEN)?.is_some() {
            return Ok(());
        }
        // One who was invited has no password of the room, whatever arrived here.
        let present = shared::load::<Vec<u8>>(engine, PASSWORD)?;
        let present = present.filter(|_| engine.is_owners() && !is_unproven);
        keep_password(engine, present.map(|(_, verifier)| verifier).as_ref())
    })
}

/// After a change by somebody who showed the old one. The Human's other machines that
/// are there learn the new one, with the same proof. The others stay with the old one.
pub(crate) fn tell_password(hub: &std::sync::Arc<Hub>, old: Secret, verifier: Vec<u8>) {
    let machines: Vec<_> = lock(&hub.links).keys().copied().collect();
    for machine in machines {
        let is_own = |active: &mut crate::hub::Active| {
            Ok::<_, DaemonError>(active.engine.is_same_human(machine))
        };
        if !hub.with(is_own).unwrap_or(false) {
            continue;
        }
        let (task_hub, old, verifier) = (hub.clone(), old.clone(), verifier.clone());
        hub.spawn(async move {
            let asked = PeerAsked::Password { verifier };
            // If it fails, that machine asks for the old one.
            let _ = far::ask(&task_hub, machine, &asked, Some((Knows::Password, old))).await;
        });
    }
}

pub(super) fn change(hub: &Hub, shown: Proven, verifier: &Vec<u8>) -> Result<(), DaemonError> {
    if !matches!(shown, Proven(Some(Knows::Password))) {
        return Err(missing(hub)?.into());
    }
    Verifier::from_bytes(verifier)?;
    hub.with(|active| keep_password(&active.engine, Some(verifier)))
}

/// What to say when the password would be needed.
pub(super) fn missing(hub: &Hub) -> Result<ProofProblem, DaemonError> {
    let is_known = hub.with(|active| proven(&active.engine))?.is_some();
    let name = own_name(hub);
    Ok(match is_known {
        true => ProofProblem::Password(name),
        false => ProofProblem::OnlyThere(name),
    })
}

/// Where the wrong ones from other machines are counted. Each secret has its own
/// counter, or somebody who knows one could guess the other without a limit.
pub(super) fn counter(knows: Knows, area: Area) -> &'static str {
    match (knows, area) {
        (Knows::Password, _) => "far_password_attempts",
        (_, Area::Ssh) => "far_ssh_pin_attempts",
        (_, Area::Starts) => "far_start_pin_attempts",
    }
}
