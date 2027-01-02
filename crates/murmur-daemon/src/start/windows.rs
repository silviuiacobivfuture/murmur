//! Whether a new agent gets a window, if nobody said so for this one. `shows` is the only
//! place that decides it, also for agents that murmur starts by itself.

use std::sync::Arc;

use murmur_core::MachineId;
use murmur_engine::Engine;
use murmur_proto::{Activity, StartWindows};

use crate::{
    DaemonError,
    house::House,
    hub::{Hub, now},
    own, shared,
};

/// For all machines. In the group of the own machines, and without one in the first room.
const ALL: &str = "start_windows";
/// For this machine alone, at the same place. Not shared.
const HERE: &str = "start_windows_here";

fn place(house: &House) -> Arc<Hub> {
    let group = house.own.group();
    group.unwrap_or_else(|| house.first().hub.clone())
}

fn stored(engine: &Engine) -> Option<(u64, bool)> {
    shared::load(engine, ALL).ok().flatten()
}

/// What is chosen, and what this machine can do. `hub` knows the desktop part.
pub(crate) fn now_here(house: &House, hub: &Hub) -> StartWindows {
    let chosen = place(house).with(|active| {
        let engine = &active.engine;
        let all = stored(engine).is_none_or(|(_, shown)| shown);
        let own = shared::load::<Option<bool>>(engine, HERE)?;
        Ok::<_, DaemonError>((all, own.and_then(|(_, own)| own)))
    });
    let (all, own) = chosen.unwrap_or((true, None));
    let starter = house.starter.as_ref();
    StartWindows {
        all,
        own,
        no_window: hub.fleet.starts.desk.terminal().is_err(),
        no_background: starter.is_none_or(|starter| !starter.background),
    }
}

/// Whether the next agent here gets a window.
pub(crate) fn shows(house: &House, hub: &Hub) -> bool {
    now_here(house, hub).shows()
}

/// `None` is a window for all machines, and for this one the same as for all.
pub(crate) fn set(house: &House, shown: Option<bool>, everywhere: bool) -> Result<(), DaemonError> {
    let place = place(house);
    match everywhere {
        true => shared::change_here(&place, ALL, shown.unwrap_or(true))?,
        false => place.with(|active| shared::save_here(&active.engine, HERE, &shown))?,
    }
    house.tell_all(&Activity::StatusChanged);
    Ok(())
}

/// For `Facts`, only in the group itself.
pub(crate) fn facts(engine: &Engine, group: Option<[u8; 16]>) -> Option<(u64, bool)> {
    stored(engine).filter(|_| group == Some(engine.room().id))
}

/// Another machine said something about itself. The newest choice wins.
pub(crate) fn heard(hub: &Hub, peer: MachineId) -> Result<(), DaemonError> {
    if !own::is_or_will_be_place(hub) {
        return Ok(());
    }
    let Some(new) = hub.fleet.of(peer).and_then(|facts| facts.start_windows) else {
        return Ok(());
    };
    // Asked first, because an update wakes every task.
    let is_new = hub.with(|active| {
        let stored = stored(&active.engine);
        Ok::<_, DaemonError>(stored.is_none_or(|stored| stored < new))
    })?;
    if is_new {
        hub.update_from(peer, |engine| shared::adopt(engine, ALL, &new, now()))?;
        if let Some(house) = hub.fleet.house() {
            house.tell_all(&Activity::StatusChanged);
        }
    }
    Ok(())
}
