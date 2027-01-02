//! Agents that read the log. One switch of the Human decides for all their machines, and
//! each reading is written down.

use std::sync::Arc;

use murmur_core::{Address, MachineId};
use murmur_engine::{Engine, EngineError};
use murmur_proto::{Activity, LogLevel, LogPart, Refused};

use super::record;
use crate::{
    DaemonError,
    clients::By,
    house::House,
    hub::{Hub, now},
    own, shared,
};

/// In the group of the own machines, and without one in the first room.
const CLOSED: &str = "log_closed";

fn place(house: &House) -> Arc<Hub> {
    let group = house.own.group();
    group.unwrap_or_else(|| house.first().hub.clone())
}

fn stored(engine: &Engine) -> Option<(u64, bool)> {
    shared::load(engine, CLOSED).ok().flatten()
}

fn is_closed_in(hub: &Hub) -> bool {
    let stored = hub.with(|active| Ok::<_, DaemonError>(stored(&active.engine)));
    stored.ok().flatten().is_some_and(|(_, closed)| closed)
}

pub(crate) fn is_closed(house: &House) -> bool {
    is_closed_in(&place(house))
}

/// For what another machine asks for one of its agents. This machine decides itself, so
/// one that did not hear of the switch yet gets nothing.
pub(crate) fn require_open(hub: &Hub) -> Result<(), DaemonError> {
    match is_closed_in(hub) {
        true => Err(Refused::LogClosed.into()),
        false => Ok(()),
    }
}

pub(super) fn set(house: &House, allowed: bool) -> Result<(), DaemonError> {
    shared::change_here(&place(house), CLOSED, !allowed)?;
    let text = match allowed {
        true => "Agents may read the log from now on",
        false => "Agents may not read the log any more",
    };
    let record = record(LogLevel::Info, LogPart::Login, text.into());
    house.first().hub.fleet.journal.write(record);
    house.tell_all(&Activity::StatusChanged);
    Ok(())
}

/// For `Facts`, only in the group itself.
pub(crate) fn closed(engine: &Engine, group: Option<[u8; 16]>) -> Option<(u64, bool)> {
    stored(engine).filter(|_| group == Some(engine.room().id))
}

/// Another machine said something about itself. The newest choice wins.
pub(crate) fn heard(hub: &Hub, peer: MachineId) -> Result<(), DaemonError> {
    if !own::is_group(hub) {
        return Ok(());
    }
    let Some(new) = hub.fleet.of(peer).and_then(|facts| facts.log_closed) else {
        return Ok(());
    };
    // Asked first, because an update wakes every task.
    let is_new = hub.with(|active| {
        let stored = stored(&active.engine);
        Ok::<_, DaemonError>(stored.is_none_or(|stored| stored < new))
    })?;
    if is_new {
        hub.update_from(peer, |engine| shared::adopt(engine, CLOSED, &new, now()))?;
        if let Some(house) = hub.fleet.house() {
            house.tell_all(&Activity::StatusChanged);
        }
    }
    Ok(())
}

/// Who reads, if they may: an agent here, and the switch is on. The page never is an agent,
/// whatever it says: who holds the phone would need no password.
pub(super) fn reader(house: &House, session: &str, by: &By) -> Result<Address, DaemonError> {
    if by.is_page {
        return Err(DaemonError::Locked);
    }
    let room = house.room_with(session).ok_or(EngineError::NotEnabled)?;
    let who = room.hub.with(|active| active.engine.address(session))?;
    if is_closed(house) {
        note(
            house,
            format!("{who} wanted to read the log, which is turned off"),
        );
        return Err(Refused::LogClosed.into());
    }
    Ok(who)
}

pub(super) fn note(house: &House, text: String) {
    let record = record(LogLevel::Info, LogPart::Login, text);
    house.first().hub.fleet.journal.write(record);
}
