//! Keeps the list of the Human and the lists of their rooms the same. What is newer wins,
//! but only the list itself takes a net away. The first start takes over what the rooms
//! have.

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

use murmur_core::{Label, MachineId};
use murmur_engine::{AllowMark, NetMark};
use murmur_proto::NetId;

use crate::{
    DaemonError, OwnError,
    house::House,
    hub::{Hub, now},
    own::{own_rooms, rooms},
};

/// As many as the engine keeps.
const MOST: usize = 32;
/// The machine that changed the list writes it into its rooms itself. Others help only if
/// it is still missing after this time, or each would write the same.
const ITS_TURN: u64 = 10_000;

/// The list as it is in one place.
#[derive(Debug, Clone, Default)]
pub(super) struct Marks {
    pub(super) nets: Vec<NetMark>,
    pub(super) allowed: Vec<AllowMark>,
    /// The net of the room.
    pub(super) own: Option<NetId>,
}

/// A change for one place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Write {
    Net(NetId, Option<Label>),
    Allowed(NetId, MachineId, bool),
}

/// `name`, or with a number if another net has it.
pub(super) fn free_name(name: &Label, used: &BTreeSet<Label>) -> Label {
    if !used.contains(name) {
        return name.clone();
    }
    let short: String = name.as_str().chars().take(50).collect();
    let numbered = (2..).map(|number| format!("{}-{number}", short.trim_end_matches('-')));
    let mut free = numbered.filter_map(|name| name.parse::<Label>().ok());
    // There is always one, since only so many are in use.
    free.find(|name| !used.contains(name))
        .unwrap_or_else(|| name.clone())
}

/// What the list gets from the rooms. The keys of the machines are those of the group.
pub(super) fn taken(list: &Marks, rooms: &[Marks]) -> Vec<Write> {
    let mut names: BTreeMap<&NetId, Option<Label>> = list
        .nets
        .iter()
        .map(|mark| (&mark.net, mark.name.clone()))
        .collect();
    let mut used: BTreeSet<Label> = names.values().flatten().cloned().collect();
    let mut writes = Vec::new();
    for room in rooms {
        for mark in &room.nets {
            let Some(name) = &mark.name else { continue };
            let is_wanted = match names.get(&mark.net) {
                None => true,
                Some(Some(_)) => false,
                // It was taken out of the list. Somebody moved a room there since.
                Some(None) => room.own.as_ref() == Some(&mark.net),
            };
            if !is_wanted || used.len() >= MOST {
                continue;
            }
            let name = free_name(name, &used);
            used.insert(name.clone());
            names.insert(&mark.net, Some(name.clone()));
            writes.push(Write::Net(mark.net.clone(), Some(name)));
        }
    }
    let said: BTreeSet<_> = list
        .allowed
        .iter()
        .map(|mark| (&mark.net, mark.machine))
        .collect();
    let mut found: BTreeMap<(&NetId, MachineId), BTreeSet<bool>> = BTreeMap::new();
    for mark in rooms.iter().flat_map(|room| &room.allowed) {
        let key = (&mark.net, mark.machine);
        if matches!(names.get(&mark.net), Some(Some(_))) && !said.contains(&key) {
            found.entry(key).or_default().insert(mark.allowed);
        }
    }
    for ((net, machine), values) in found {
        // Rooms that disagree stay as they are, until the Human decides.
        if let (1, Some(allowed)) = (values.len(), values.first()) {
            writes.push(Write::Allowed(net.clone(), machine, *allowed));
        }
    }
    writes
}

/// What a room gets from the list, and whether something is left for later.
pub(super) fn missing(list: &Marks, room: &Marks, until: u64) -> (Vec<Write>, bool) {
    let (mut writes, mut is_later) = (Vec::new(), false);
    let mut write = |at: u64, write: Write| match at <= until {
        true => writes.push(write),
        false => is_later = true,
    };
    let names: BTreeMap<_, _> = list
        .nets
        .iter()
        .map(|mark| (&mark.net, mark.name.is_some()))
        .collect();
    // First, since a net that is gone keeps no machine.
    for mark in &list.allowed {
        let its = room
            .allowed
            .iter()
            .find(|its| its.net == mark.net && its.machine == mark.machine);
        let is_listed = names.get(&mark.net) == Some(&true);
        let is_wanted = match its {
            Some(its) => its.allowed != mark.allowed && its.at < mark.at,
            None => is_listed,
        };
        if is_wanted {
            write(
                mark.at,
                Write::Allowed(mark.net.clone(), mark.machine, mark.allowed),
            );
        }
    }
    for mark in &list.nets {
        let its = room.nets.iter().find(|its| its.net == mark.net);
        let is_wanted = match its {
            Some(its) => its.name != mark.name && its.at < mark.at,
            None => mark.name.is_some(),
        };
        // The room cannot lose the net that it is on.
        if is_wanted && (mark.name.is_some() || room.own.as_ref() != Some(&mark.net)) {
            write(mark.at, Write::Net(mark.net.clone(), mark.name.clone()));
        }
    }
    (writes, is_later)
}

fn marks(hub: &Hub) -> Result<Option<Marks>, DaemonError> {
    hub.with(|active| {
        let engine = &active.engine;
        // Not before the log arrived, or it would be written twice.
        Ok::<_, DaemonError>(engine.is_member(engine.id()).then(|| Marks {
            nets: engine.net_marks(),
            allowed: engine.allow_marks(),
            own: engine.room_net().cloned(),
        }))
    })
}

fn carry_out(hub: &Hub, writes: Vec<Write>) -> Result<(), DaemonError> {
    if writes.is_empty() {
        return Ok(());
    }
    hub.update(|engine| {
        for write in writes {
            let done = match write {
                Write::Net(net, name) => engine.set_net(net, name, now()),
                Write::Allowed(net, machine, allowed) => {
                    engine.set_allowed(&net, machine, allowed, now())
                }
            };
            match done {
                // A room from before can have others. It keeps those.
                Err(murmur_engine::EngineError::TooManyNets) => {}
                done => done?,
            }
        }
        Ok::<_, DaemonError>(())
    })
}

/// Keeps both the same. `is_mine` after a change on this machine, which then writes it at
/// once. Returns whether to look again soon.
pub(crate) fn in_step(house: &House, is_mine: bool) -> Result<bool, DaemonError> {
    let group = house.own.group().ok_or(OwnError::NoPassword)?;
    let (by_key, keys) = group.with(|active| {
        let engine = &active.engine;
        Ok::<_, DaemonError>((rooms::by_room_key(engine)?, rooms::rooms_of(engine)?))
    })?;
    let mut copies: Vec<([u8; 16], Arc<Hub>, Marks)> = Vec::new();
    for room in own_rooms(house) {
        if let (Some(id), Some(marks)) = (room.hub.room_id(), marks(&room.hub)?) {
            copies.push((id, room.hub.clone(), marks));
        }
    }
    let in_group: Vec<_> = copies
        .iter()
        .map(|(_, _, marks)| {
            let allowed = marks.allowed.iter().filter_map(|mark| {
                let machine = *by_key.get(&mark.machine)?;
                Some(AllowMark {
                    machine,
                    ..mark.clone()
                })
            });
            Marks {
                allowed: allowed.collect(),
                ..marks.clone()
            }
        })
        .collect();
    let Some(list) = marks(&group)? else {
        return Ok(true);
    };
    carry_out(&group, taken(&list, &in_group))?;
    let Some(list) = marks(&group)? else {
        return Ok(true);
    };
    let until = match is_mine {
        true => u64::MAX,
        false => now().saturating_sub(ITS_TURN),
    };
    let mut is_later = false;
    for (id, hub, marks) in copies {
        let of_room = |mark: &AllowMark| {
            let its = keys
                .iter()
                .find(|(machine, room, _)| *machine == mark.machine && *room == id);
            Some(AllowMark {
                machine: its?.2,
                ..mark.clone()
            })
        };
        let list = Marks {
            allowed: list.allowed.iter().filter_map(of_room).collect(),
            ..list.clone()
        };
        let (writes, later) = missing(&list, &marks, until);
        carry_out(&hub, writes)?;
        is_later |= later;
    }
    Ok(is_later)
}

#[cfg(test)]
mod tests;
