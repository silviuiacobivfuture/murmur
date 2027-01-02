//! What other machines and screens see of the group. It is worked out once after each
//! change, since whoever asks holds the lock of a room, and two locks at once could wait
//! for each other.

use std::sync::{Arc, Mutex};

use murmur_core::MachineId;
use murmur_engine::Engine;
use murmur_proto::{Facts, ForgottenInfo, Guessed, LoginInfo, OwnFacts, OwnMachine};

use super::{adopt, in_rooms, load, lost, nets, password, rooms};
use crate::{
    DaemonError, door,
    house::House,
    hub::{Hub, lock},
    human::proven,
};

/// In `Fleet`.
#[derive(Default)]
pub(crate) struct State {
    told: Mutex<Option<OwnFacts>>,
    info: Mutex<LoginInfo>,
}

/// For `Facts` in a room or in the group itself.
pub(crate) fn facts(state: &State, engine: &Engine) -> Option<OwnFacts> {
    let told = lock(&state.told).clone()?;
    Some(match engine.room().id == told.group {
        true => told,
        // In a room it says only which group and password this is.
        false => OwnFacts {
            group: told.group,
            password: told.password,
            ..OwnFacts::default()
        },
    })
}

pub(crate) fn info(house: &House) -> LoginInfo {
    let mut info = lock(&house.first().hub.fleet.own.info).clone();
    if let Some(group) = house.own.group() {
        let online: Vec<_> = lock(&group.links).keys().copied().collect();
        let names: Vec<_> = online
            .iter()
            .filter_map(|id| group.machine_name(*id))
            .collect();
        for machine in &mut info.machines {
            machine.online = machine.is_this || names.contains(&machine.name);
        }
    }
    info
}

/// What the machines said that this one is connected to.
pub(super) fn heard_with(hub: &Hub) -> Vec<(MachineId, OwnFacts)> {
    let machines: Vec<_> = lock(&hub.links).keys().copied().collect();
    let its = |id: MachineId| {
        let facts: Facts = hub.fleet.of(id)?;
        let is_own = hub.with(|active| Ok::<_, DaemonError>(active.engine.is_same_human(id)));
        Some((id, facts.own.filter(|_| is_own.unwrap_or(false))?))
    };
    machines.into_iter().filter_map(its).collect()
}

/// Whether another own machine said what it has, since this one logged in. Then `rooms::list`
/// has that too: the task that notes it otherwise may come later.
pub(crate) fn was_told(house: &House) -> Result<bool, DaemonError> {
    let Some(group) = house.own.group() else {
        return Ok(false);
    };
    if heard_with(&group).is_empty() {
        return Ok(false);
    }
    rooms::note(house)?;
    Ok(true)
}

pub(super) fn heard(hub: &Hub) -> Vec<OwnFacts> {
    heard_with(hub)
        .into_iter()
        .map(|(_, facts)| facts)
        .collect()
}

/// Works it out again, and tells everybody if it is something new.
pub(super) fn refresh(house: &House) -> Result<(), DaemonError> {
    let state = &house.first().hub.fleet.own;
    let Some(group) = house.own.group() else {
        return Ok(());
    };
    let day = house.timing.forgotten.as_millis() as u64;
    let (mut told, mut info) = group.with(|active| {
        let engine = &active.engine;
        let (shared, proven) = (password::shared(engine)?, proven(engine)?);
        let waiting = lost::waiting(engine)?;
        let told = OwnFacts {
            group: active.enrolment.room,
            password: shared.as_deref().map(password::mark).unwrap_or_default(),
            machines: rooms::known(engine)?,
            changes: password::changes(engine)?,
            forgotten: waiting.iter().map(|one| one.what.clone()).collect(),
            stopped: lost::stopped(engine)?,
            guessed: None,
            nets: nets::known(engine)?,
        };
        let machine = |(id, name)| OwnMachine {
            name,
            is_this: id == engine.id(),
            online: id == engine.id(),
        };
        let info = LoginInfo {
            has_password: true,
            from_room: load(engine, adopt::FROM)?,
            machines: engine.machines().into_iter().map(machine).collect(),
            forgotten: waiting
                .iter()
                .map(|one| ForgottenInfo {
                    machine: one.what.machine.clone(),
                    counts_at: one.heard + day,
                })
                .collect(),
            is_behind: proven.is_some() && proven != shared,
            others: Vec::new(),
            ..LoginInfo::default()
        };
        Ok::<_, DaemonError>((told, info))
    })?;
    told.guessed = guessed(house, &group)?;
    let others = heard(&group).into_iter().filter_map(|facts| facts.guessed);
    info.guessed = others.chain(told.guessed.clone()).max_by_key(|one| one.at);
    for room in in_rooms(house) {
        for (machine, facts) in heard_with(&room.hub) {
            let name = room.hub.machine_name(machine);
            info.others
                .extend(name.filter(|_| facts.password != told.password));
        }
    }
    info.others.sort();
    info.others.dedup();
    let is_new = {
        let (mut old, mut old_info) = (lock(&state.told), lock(&state.info));
        let is_new = old.as_ref() != Some(&told) || *old_info != info;
        (*old, *old_info) = (Some(told), info);
        is_new
    };
    if is_new {
        for hub in house.rooms().iter().map(|room| &room.hub).chain([&group]) {
            hub.changed();
        }
    }
    Ok(())
}

/// Who tries passwords here, at the group or at any room.
fn guessed(house: &House, group: &Arc<Hub>) -> Result<Option<Guessed>, DaemonError> {
    let Some(machine) = group.machine_name(group.key.id()) else {
        return Ok(None);
    };
    let mut newest = None;
    for hub in in_rooms(house).iter().map(|room| &room.hub).chain([group]) {
        let here = hub.with(|active| door::guesser(&active.engine))?;
        newest = newest.max(here.map(|(from, at)| (at, from)));
    }
    Ok(newest.map(|(at, from)| Guessed { machine, from, at }))
}
