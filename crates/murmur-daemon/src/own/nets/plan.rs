//! What a move of a room would do. It changes nothing. Whatever murmur cannot do or does
//! not know is said, and the Human decides.

use std::{collections::BTreeMap, sync::Arc};

use murmur_core::{Label, MachineId};
use murmur_engine::EngineError;
use murmur_proto::{
    Failure, MachineInfo, MoveFate, MoveMachine, MovePreview, NetCondition, NetId, NetInfo, OwnNets,
};

use super::{kept, list, told};
use crate::{
    DaemonError, NetsError, OwnError,
    house::{House, Room, hex},
    hub::{Hub, lock},
    own::{in_rooms, rooms},
    status::status,
};

pub(super) struct Plan {
    pub(super) preview: MovePreview,
    pub(super) blocked: Option<NetsError>,
    pub(super) room: Arc<Room>,
    pub(super) from: Option<(NetId, Label)>,
    pub(super) to: (NetId, Label),
    /// The key in the group of each machine of the preview, in the same order.
    pub(super) keys: Vec<Option<MachineId>>,
}

/// What is known of the Human's machines.
struct Known {
    nets: Vec<NetInfo>,
    said: Vec<OwnNets>,
    /// From the key in a room to the one in the group.
    keys: BTreeMap<MachineId, MachineId>,
    names: BTreeMap<[u8; 16], Label>,
    off: Vec<MachineId>,
}

fn known(group: &Hub, to: &NetId) -> Result<Known, DaemonError> {
    group.with(|active| {
        let engine = &active.engine;
        let marks = engine.allow_marks().into_iter();
        let all = rooms::known(engine)?.into_iter().flat_map(|one| one.rooms);
        Ok::<_, DaemonError>(Known {
            nets: engine.nets(),
            said: told::known(engine)?,
            keys: rooms::by_room_key(engine)?,
            names: all.map(|room| (room.id, room.name)).collect(),
            off: marks
                .filter(|mark| !mark.allowed && mark.net == *to)
                .map(|mark| mark.machine)
                .collect(),
        })
    })
}

/// What becomes of a machine of the Human.
pub(super) fn fate(
    state: NetCondition,
    (is_this, is_online): (bool, bool),
    (stays, is_off): (bool, bool),
) -> MoveFate {
    match state {
        // What a machine said before it went is no news of now.
        _ if !is_this && !is_online => MoveFate::Off,
        NetCondition::Active => MoveFate::IsThere,
        _ if stays => MoveFate::Stays,
        // The Human says it here, with the password.
        _ if is_off && !is_this => MoveFate::TakenOff,
        NetCondition::SignedIn => MoveFate::Moves,
        NetCondition::NotSignedIn => MoveFate::NotSignedIn,
        NetCondition::NotTold => MoveFate::NotTold,
        NetCondition::Silent => MoveFate::Silent,
        NetCondition::Unclear => MoveFate::Unclear,
    }
}

fn net_of(room: &Room, group: &Hub) -> Result<Option<(NetId, Label)>, DaemonError> {
    let (id, name) = room.hub.with(|active| {
        let engine = &active.engine;
        let net = engine.room_net().cloned();
        let name = net.as_ref().and_then(|net| engine.net_name(net));
        Ok::<_, DaemonError>((net, name))
    })?;
    let Some(id) = id else { return Ok(None) };
    let listed = group.with(|active| Ok::<_, DaemonError>(active.engine.net_name(&id)))?;
    Ok(listed.or(name).map(|name| (id, name)))
}

/// All but what changes by itself, such as times.
fn mark(preview: &MovePreview, nets: (Option<&NetId>, &NetId)) -> Result<String, DaemonError> {
    let mut machines = preview.machines.clone();
    for machine in &mut machines {
        machine.seen = None;
    }
    let all = (&preview.id, nets, &machines);
    let text = serde_json::to_string(&all).map_err(|_| EngineError::Internal)?;
    let hash = blake3::derive_key("murmur move of a room v1", text.as_bytes());
    Ok(hex(&hash[..16]))
}

pub(super) fn plan(
    house: &House,
    typed: &str,
    net: &Label,
    stay: &[Label],
) -> Result<Plan, DaemonError> {
    let group = house.own.group().ok_or(OwnError::NoPassword)?;
    let room = house.find(typed)?;
    let (id, name) = room.hub.room().ok_or(DaemonError::NoRoom)?;
    let is_foreign = room
        .hub
        .with(|active| Ok::<_, DaemonError>(active.engine.is_foreign_room()))?;
    if is_foreign {
        return Err(EngineError::OwnerOnly.into());
    }
    let to = group.with(|active| active.engine.find_net(net))?;
    let from = net_of(&room, &group)?;
    let known = known(&group, &to)?;
    let status = status(house, &room.hub)?;
    for name in stay {
        if !status.machines.iter().any(|one| one.name == *name) {
            return Err(EngineError::UnknownMachine(name.clone()).into());
        }
    }
    let online: Vec<_> = lock(&group.links).keys().copied().collect();
    let in_room: Vec<_> = in_rooms(house)
        .iter()
        .filter_map(|room| room.hub.room())
        .collect();
    let name_of = |room: &[u8; 16]| {
        let here = in_room.iter().find(|(id, _)| id == room);
        here.map(|(_, name)| name)
            .or(known.names.get(room))
            .cloned()
    };
    let machine = |one: &MachineInfo| {
        let key = match one.is_this {
            true => Some(group.key.id()),
            false => known.keys.get(&one.id).copied(),
        };
        let said = key.and_then(|key| known.said.iter().find(|said| said.machine == key));
        let is_online = key.map_or(one.online, |key| online.contains(&key));
        let fate = match one.is_foreign {
            true => MoveFate::NotYours,
            false => fate(
                list::state_of(said, &to, &known.nets),
                (one.is_this, is_online),
                (
                    stay.contains(&one.name),
                    key.is_some_and(|key| known.off.contains(&key)),
                ),
            ),
        };
        let others = said.iter().flat_map(|said| &said.rooms);
        let mut loses: Vec<_> = others
            .filter(|other| fate == MoveFate::Moves && other.room != id && other.net != to)
            .filter_map(|other| name_of(&other.room))
            .collect();
        loses.sort();
        let seen = key.filter(|_| !one.is_this && !is_online);
        let machine = MoveMachine {
            name: one.name.clone(),
            is_this: one.is_this,
            human: one.human.clone().filter(|_| one.is_foreign),
            agents: one.agents.iter().map(|agent| agent.name.clone()).collect(),
            fate,
            loses,
            seen: seen.and_then(|key| list::seen(&group, key, said)),
        };
        (key, machine)
    };
    let (keys, machines): (Vec<_>, Vec<_>) = status.machines.iter().map(machine).unzip();
    let is_done = from.as_ref().is_some_and(|(from, _)| *from == to)
        && machines.iter().all(|one| one.fate == MoveFate::IsThere);
    let comes = machines.iter().any(|one| one.is_this && one.fate.comes());
    let blocked = match () {
        () if group.with(|active| kept::is_moving(&active.engine))? => Some(NetsError::Moving),
        () if is_done => Some(NetsError::AlreadyThere(net.clone())),
        () if !comes => Some(NetsError::Elsewhere(net.clone())),
        () => None,
    };
    let mut preview = MovePreview {
        room: name,
        id: hex(&id),
        from: from.as_ref().map(|(_, name)| name.clone()),
        to: net.clone(),
        machines,
        blocked: blocked
            .clone()
            .map(|error| Failure::from(&DaemonError::from(error))),
        mark: String::new(),
    };
    preview.mark = mark(&preview, (from.as_ref().map(|(id, _)| id), &to))?;
    Ok(Plan {
        preview,
        blocked,
        room,
        from,
        to: (to, net.clone()),
        keys,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// None of the two is this machine unless it says so.
    #[test]
    fn only_a_machine_that_can_switch_moves() {
        let on = (false, true);
        let no = (false, false);
        for (state, expected) in [
            (NetCondition::Active, MoveFate::IsThere),
            (NetCondition::SignedIn, MoveFate::Moves),
            (NetCondition::NotSignedIn, MoveFate::NotSignedIn),
            (NetCondition::NotTold, MoveFate::NotTold),
            (NetCondition::Silent, MoveFate::Silent),
            (NetCondition::Unclear, MoveFate::Unclear),
        ] {
            assert_eq!(fate(state, on, no), expected);
            assert_eq!(fate(state, (false, false), no), MoveFate::Off);
        }
        assert_eq!(
            fate(NetCondition::SignedIn, on, (true, false)),
            MoveFate::Stays
        );
        let off = (false, true);
        assert_eq!(fate(NetCondition::SignedIn, on, off), MoveFate::TakenOff);
        assert_eq!(
            fate(NetCondition::SignedIn, (true, true), off),
            MoveFate::Moves
        );
    }
}
