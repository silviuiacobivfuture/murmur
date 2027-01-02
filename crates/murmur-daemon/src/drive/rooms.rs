//! With which model and effort new agents of a room start, if nobody says it for one of
//! them. The same on all machines of the Human in the room: the newest choice wins.

use std::sync::Arc;

use murmur_core::MachineId;
use murmur_engine::Engine;
use murmur_proto::Tune;

use super::set::check;
use crate::{
    DaemonError,
    hub::{Hub, now},
    shared::{self, Stamped, Verdict},
};

const START_TUNE: &str = "start_tune";

/// When it was set, and what it is.
pub(crate) fn stored(engine: &Engine) -> Result<Stamped<Tune>, DaemonError> {
    Ok(shared::load(engine, START_TUNE)?.unwrap_or_default())
}

pub(super) fn set(hub: &Hub, tune: Tune) -> Result<(), DaemonError> {
    check(&tune)?;
    shared::change_here(hub, START_TUNE, tune)?;
    hub.changed();
    Ok(())
}

/// What a new agent starts with, where `own` leaves something open.
pub(crate) fn with_defaults(hub: &Hub, own: &Tune) -> Result<Tune, DaemonError> {
    let (_, tune) = hub.with(|active| stored(&active.engine))?;
    Ok(own.or(&tune))
}

/// Another machine said something about itself. Only one of the same Human counts.
pub(crate) fn heard(hub: &Arc<Hub>, peer: MachineId) -> Result<(), DaemonError> {
    let Some(new) = hub.fleet.of(peer).and_then(|facts| facts.start_tune) else {
        return Ok(());
    };
    if check(&new.1).is_err() {
        return Ok(());
    }
    // Asked first, because an update wakes every task.
    let is_new = hub.with(|active| {
        let engine = &active.engine;
        Ok::<_, DaemonError>(engine.is_same_human(peer) && stored(engine)? < new)
    })?;
    if is_new {
        let adopt = |engine: &mut Engine| shared::adopt(engine, START_TUNE, &new, now());
        if hub.update(adopt)? == Verdict::Adopted {
            hub.changed();
        }
    }
    Ok(())
}
