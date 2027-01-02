//! What is gone: a machine that was lost or stolen, and a password that nobody knows any
//! more.

use std::{collections::BTreeSet, sync::Arc};

use murmur_core::{Label, MachineId};
use murmur_engine::{Engine, EngineError};
use murmur_proto::{Forgotten, Secret};
use serde::{Deserialize, Serialize};

use super::{
    in_rooms, load,
    password::{self, check_new, keep, make, spread},
    rooms, save, told,
};
use crate::{
    DaemonError, OwnError,
    house::House,
    hub::{Hub, now},
    login::Compared,
    profile::random,
    shared::{self, PASSWORD},
};

/// New passwords that wait.
const FORGOTTEN: &str = "password_forgotten";
/// Those that somebody stopped. All machines tell each other.
const STOPPED: &str = "password_stopped";
/// Those whose day is over on this machine. Nobody else is told, because each machine waits
/// its own day: else the first one would end it on all others, which then never take it.
const COUNTED: &str = "password_counted";
/// More than anybody needs. A program could begin them without end.
const MAX_WAITING: usize = 4;
const MAX_STOPPED: usize = 256;

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct Waiting {
    pub(super) what: Forgotten,
    /// When this machine heard of it, by its own clock.
    pub(super) heard: u64,
}

pub(super) fn waiting(engine: &Engine) -> Result<Vec<Waiting>, DaemonError> {
    load(engine, FORGOTTEN)
}

pub(super) fn stopped(engine: &Engine) -> Result<Vec<[u8; 16]>, DaemonError> {
    load(engine, STOPPED)
}

/// Another password that counts after a day, unless somebody stops it on any machine.
pub(super) async fn forgot(house: &House, new: Secret) -> Result<(), DaemonError> {
    let _alone = house.own.alone.lock().await;
    let group = house.own.group().ok_or(OwnError::NoPassword)?;
    check_new(house, &new)?;
    let made = make(new).await?;
    let machine = group
        .machine_name(group.key.id())
        .ok_or(DaemonError::NoRoom)?;
    let what = Forgotten {
        id: random()?,
        machine,
        key: made.signer.id(),
        verifier: made.verifier,
    };
    group.with(|active| {
        let engine = &active.engine;
        let mut all = waiting(engine)?;
        if all.len() >= MAX_WAITING {
            return Err(OwnError::AlreadyForgotten.into());
        }
        all.push(Waiting { what, heard: now() });
        save(engine, FORGOTTEN, &all)
    })?;
    told::refresh(house)
}

/// Ends all that wait, on every machine.
pub(super) async fn stop(house: &House) -> Result<(), DaemonError> {
    let _alone = house.own.alone.lock().await;
    let group = house.own.group().ok_or(OwnError::NoPassword)?;
    group.with(|active| {
        let engine = &active.engine;
        let ids: Vec<_> = waiting(engine)?.iter().map(|one| one.what.id).collect();
        end(engine, STOPPED, ids)
    })?;
    told::refresh(house)
}

/// `kind` is `STOPPED` or `COUNTED`.
fn end(engine: &Engine, kind: &str, ids: Vec<[u8; 16]>) -> Result<(), DaemonError> {
    let mut over: Vec<[u8; 16]> = load(engine, kind)?;
    over.extend(ids);
    over.dedup();
    let extra = over.len().saturating_sub(MAX_STOPPED);
    over.drain(..extra);
    let mut all = waiting(engine)?;
    all.retain(|one| !over.contains(&one.what.id));
    save(engine, kind, &over)?;
    save(engine, FORGOTTEN, &all)
}

/// Takes what others say, lets a new password count when its day is over, and removes a
/// machine from the rooms here that another one removed from the group.
pub(super) fn settle(house: &House) -> Result<(), DaemonError> {
    let group = house.own.group().ok_or(DaemonError::NoRoom)?;
    let heard = told::heard(&group);
    let day = house.timing.forgotten.as_millis() as u64;
    let due = group.with(|active| {
        let engine = &active.engine;
        let (mut over, mut all) = (stopped(engine)?, waiting(engine)?);
        let counted: Vec<[u8; 16]> = load(engine, COUNTED)?;
        let before = (over.clone(), all.clone());
        for facts in &heard {
            for what in facts.forgotten.iter().cloned() {
                let is_known = all.iter().any(|one| one.what.id == what.id);
                // It still waits there, and its day is over here.
                let is_new = !is_known && !counted.contains(&what.id);
                if is_new && all.len() < MAX_WAITING {
                    all.push(Waiting { what, heard: now() });
                }
            }
        }
        for facts in heard {
            hear(&mut over, &all, facts.stopped);
        }
        all.retain(|one| !over.contains(&one.what.id));
        if (&over, &all) != (&before.0, &before.1) {
            save(engine, STOPPED, &over)?;
            save(engine, FORGOTTEN, &all)?;
        }
        let mut due: Vec<_> = all
            .into_iter()
            .filter(|one| one.heard + day <= now())
            .collect();
        due.sort_by_key(|one| one.heard);
        Ok::<_, DaemonError>(due.pop().map(|one| one.what))
    })?;
    if let Some(what) = due {
        count(house, &group, what)?;
    }
    remove_here(house, &group)
}

/// What another machine says is stopped. The first ones are forgotten first, so what nobody
/// here heard of goes there. Else a stolen machine could name so many that one which the
/// Human stopped is forgotten, and begins again.
fn hear(over: &mut Vec<[u8; 16]>, all: &[Waiting], stopped: Vec<[u8; 16]>) {
    for id in stopped {
        if over.contains(&id) {
            continue;
        }
        if all.iter().any(|one| one.what.id == id) {
            over.push(id);
        } else if over.len() < MAX_STOPPED {
            over.insert(0, id);
        }
    }
    let extra = over.len().saturating_sub(MAX_STOPPED);
    over.drain(..extra);
}

/// Its day is over, and nobody stopped it.
fn count(house: &House, group: &Hub, what: Forgotten) -> Result<(), DaemonError> {
    murmur_pair::Verifier::from_bytes(&what.verifier)?;
    let known = group.with(|active| password::shared(&active.engine))?;
    if known.as_ref() != Some(&what.verifier) {
        shared::change_here(group, PASSWORD, what.verifier.clone())?;
    }
    group.with(|active| {
        let engine = &active.engine;
        keep(engine, &what.verifier, Some(what.key))?;
        end(
            engine,
            COUNTED,
            waiting(engine)?
                .into_iter()
                .map(|one| one.what.id)
                .collect(),
        )
    })?;
    spread(house, group)
}

/// Takes a machine out of the group, and out of every room here. The others do the same
/// once they hear of it. Returns the rooms in which it is not known here which one it is.
pub(super) async fn remove(
    house: &House,
    machine: &Label,
    password: Secret,
    compared: &Compared,
) -> Result<Vec<Label>, DaemonError> {
    compared.note(&password::typed(house, password).await?);
    let _alone = house.own.alone.lock().await;
    let group = house.own.group().ok_or(OwnError::NoPassword)?;
    let id = group.update(|engine| engine.remove(machine, now()))?;
    remove_here(house, &group)?;
    // A machine is left in a room, and none of the group says that this is its place. Whoever
    // has the lost one can hide its rooms, or give it another name there.
    let places: BTreeSet<_> = group.with(|active| {
        let engine = &active.engine;
        let known = rooms::known(engine)?.into_iter();
        let present = known.filter(|one| one.machine != id && engine.is_member(one.machine));
        let rooms = present.flat_map(|one| one.rooms);
        Ok::<_, DaemonError>(rooms.map(|room| (room.id, room.machine)).collect())
    })?;
    let mut missed = Vec::new();
    for room in in_rooms(house) {
        let Some((room_id, name)) = room.hub.room() else {
            continue;
        };
        let is_left = room.hub.with(|active| {
            let engine = &active.engine;
            let mut keys = engine.machines().into_iter().map(|(key, _)| key);
            Ok::<_, DaemonError>(keys.any(|key| {
                key != engine.id() && engine.is_same_human(key) && !places.contains(&(room_id, key))
            }))
        })?;
        if is_left {
            missed.push(name);
        }
    }
    told::refresh(house)?;
    Ok(missed)
}

/// Machines that are not in the group any more are taken out of the rooms here.
fn remove_here(house: &House, group: &Hub) -> Result<(), DaemonError> {
    if group.is_removed() {
        return Ok(());
    }
    let gone = group.with(|active| {
        let engine = &active.engine;
        let known = rooms::known(engine)?.into_iter().map(|one| one.machine);
        Ok::<_, DaemonError>(
            known
                .filter(|id| !engine.is_member(*id))
                .collect::<Vec<_>>(),
        )
    })?;
    for machine in gone {
        let places = rooms::shared_with(group, machine)?;
        for room in in_rooms(house) {
            let id = room.hub.room_id();
            let Some((.., key)) = places.iter().find(|place| Some(place.0) == id) else {
                continue;
            };
            let name = room.hub.with(|active| {
                let engine = &active.engine;
                let is_there = engine.is_same_human(*key) && *key != engine.id();
                let mut machines = engine.machines().into_iter().filter(|_| is_there);
                let name = machines.find_map(|(id, name)| (id == *key).then_some(name));
                Ok::<_, EngineError>(name)
            })?;
            if let Some(name) = name {
                room.hub.update(|engine| engine.remove(&name, now()))?;
            }
        }
    }
    Ok(())
}

/// Whether the machine with this key in a room was taken out of the group.
pub(super) fn was_removed(
    group: &Arc<Hub>,
    room: [u8; 16],
    key: MachineId,
) -> Result<bool, DaemonError> {
    group.with(|active| {
        let engine = &active.engine;
        let known = rooms::known(engine)?.into_iter();
        let mut gone = known.filter(|one| !engine.is_member(one.machine));
        Ok::<_, DaemonError>(gone.any(|one| {
            one.rooms
                .iter()
                .any(|it| it.id == room && it.machine == key)
        }))
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn id(number: u16) -> [u8; 16] {
        let mut id = [0; 16];
        id[..2].copy_from_slice(&number.to_be_bytes());
        id
    }

    #[test]
    fn a_flood_of_stopped_passwords_pushes_out_none_that_was_stopped_here() {
        let what = Forgotten {
            id: id(2),
            machine: "alpha".parse().unwrap(),
            key: MachineId([1; 32]),
            verifier: Vec::new(),
        };
        let waiting = [Waiting { what, heard: 0 }];
        let mut over = vec![id(1)];
        hear(&mut over, &waiting, (100..600).map(id).collect());
        assert_eq!(over.len(), MAX_STOPPED);
        // One that waits here is stopped by another machine, although the list is full.
        hear(&mut over, &waiting, vec![id(2)]);
        hear(&mut over, &waiting, (600..1200).map(id).collect());
        assert_eq!(over.len(), MAX_STOPPED);
        assert!(over.ends_with(&[id(1), id(2)]));
    }
}
