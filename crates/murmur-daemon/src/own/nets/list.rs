//! What screens show: each net, its rooms, and each machine on it.

use std::collections::{BTreeMap, BTreeSet};

use murmur_core::{Label, MachineId};
use murmur_proto::{
    GuestNet, NetCondition, NetId, NetInfo, NetLine, NetList, NetMachine, NetsRoom, NewNet,
    OwnNets, SignedIn,
};

use super::{kept, told};
use crate::{
    DaemonError, OwnError,
    house::{House, hex},
    hub::{Hub, lock},
    own::{in_rooms, rooms},
};

/// How a machine is on a net. `nets` is the whole list, since Tailscale does not tell the
/// server of each.
pub(super) fn state_of(said: Option<&OwnNets>, net: &NetId, nets: &[NetInfo]) -> NetCondition {
    let Some(said) = said else {
        return NetCondition::Silent;
    };
    if said.active.contains(net) {
        return NetCondition::Active;
    }
    let mut its = said.signed_in.iter().filter(|one| one.may_be(net));
    let same_name = nets.iter().filter(|one| one.id.tailnet == net.tailnet);
    match its.next() {
        Some(one) if one.server.is_some() || same_name.count() < 2 => NetCondition::SignedIn,
        Some(_) => match its.any(|one| one.server.is_some()) {
            true => NetCondition::SignedIn,
            false => NetCondition::Unclear,
        },
        None if said.is_told => NetCondition::NotSignedIn,
        None => NetCondition::NotTold,
    }
}

/// The networks that machines are signed in to, and that are not in the list.
pub(super) fn new_nets(all: &[(Label, OwnNets)], nets: &[NetInfo]) -> Vec<NewNet> {
    let is_listed = |one: &SignedIn| nets.iter().any(|net| one.may_be(&net.id));
    let found: Vec<(SignedIn, &Label)> = all
        .iter()
        .flat_map(|(name, said)| {
            let active = said.active.iter().cloned().map(SignedIn::from);
            let its = said.signed_in.iter().cloned().chain(active);
            its.map(move |one| (one, name))
        })
        .filter(|(one, _)| !is_listed(one))
        .collect();
    let with_server: BTreeSet<_> = found
        .iter()
        .filter(|(one, _)| one.server.is_some())
        .map(|(one, _)| one.clone())
        .collect();
    let mut new: BTreeMap<SignedIn, BTreeSet<Label>> = BTreeMap::new();
    for (one, name) in found {
        // One machine may know the server that another one does not.
        let mut same = with_server.iter().filter(|it| it.tailnet == one.tailnet);
        let key = match (&one.server, same.next(), same.next()) {
            (None, Some(known), None) => known.clone(),
            _ => one,
        };
        new.entry(key).or_default().insert(name.clone());
    }
    let ignored: Vec<_> = all.iter().flat_map(|(_, said)| &said.ignored).collect();
    let is_ignored = |net: &SignedIn| {
        ignored.iter().any(|one| {
            let same = one.server.is_none() || net.server.is_none() || one.server == net.server;
            one.tailnet == net.tailnet && same
        })
    };
    new.into_iter()
        .map(|(net, machines)| NewNet {
            is_ignored: is_ignored(&net),
            net,
            machines: machines.into_iter().collect(),
        })
        .collect()
}

/// When a machine that is away was here last, as far as this one knows.
pub(super) fn seen(group: &Hub, machine: MachineId, said: Option<&OwnNets>) -> Option<u64> {
    let at = group
        .fleet
        .left_at(machine)
        .max(said.map_or(0, |one| one.at));
    (at > 0).then_some(at)
}

struct Found {
    nets: Vec<NetInfo>,
    machines: Vec<(MachineId, Label)>,
    off: BTreeSet<(NetId, MachineId)>,
    said: Vec<OwnNets>,
    /// The Human's own rooms, on any of their machines.
    rooms: BTreeMap<[u8; 16], Label>,
}

fn found(group: &Hub) -> Result<Found, DaemonError> {
    group.with(|active| {
        let engine = &active.engine;
        let mut machines = engine.machines();
        machines.sort_by(|a, b| a.1.cmp(&b.1));
        let marks = engine.allow_marks().into_iter();
        let rooms = rooms::known(engine)?
            .into_iter()
            .filter(|one| engine.is_member(one.machine))
            .flat_map(|one| one.rooms)
            .filter(|room| room.is_own);
        let mut said = told::known(engine)?;
        said.retain(|one| engine.is_member(one.machine));
        Ok::<_, DaemonError>(Found {
            nets: engine.nets(),
            off: marks
                .filter(|mark| !mark.allowed)
                .map(|mark| (mark.net, mark.machine))
                .collect(),
            rooms: rooms.map(|room| (room.id, room.name)).collect(),
            said,
            machines,
        })
    })
}

/// The net of each room, as this machine knows it, or else the newest word about it.
fn room_nets(house: &House, said: &[OwnNets]) -> BTreeMap<[u8; 16], NetId> {
    let mut newest: Vec<_> = said.iter().collect();
    newest.sort_by_key(|one| one.at);
    let mut nets: BTreeMap<_, _> = newest
        .into_iter()
        .flat_map(|one| &one.rooms)
        .map(|room| (room.room, room.net.clone()))
        .collect();
    for room in in_rooms(house) {
        let net = room
            .hub
            .with(|active| Ok::<_, DaemonError>(active.engine.room_net().cloned()));
        if let (Some(id), Ok(Some(net))) = (room.hub.room_id(), net) {
            nets.insert(id, net);
        }
    }
    nets
}

pub(super) fn list(house: &House) -> Result<NetList, DaemonError> {
    let group = house.own.group().ok_or(OwnError::NoPassword)?;
    let all = found(&group)?;
    let online: BTreeSet<_> = lock(&group.links).keys().copied().collect();
    let this = group.key.id();
    let here: BTreeSet<_> = in_rooms(house)
        .iter()
        .filter_map(|room| room.hub.room_id())
        .collect();
    let nets = room_nets(house, &all.said);
    let rooms_on = |wanted: Option<&NetId>| {
        let its = all.rooms.iter().filter(|(id, _)| match wanted {
            Some(net) => nets.get(*id) == Some(net),
            // Not on one of the list: from before there were nets.
            None => nets.get(*id).is_none_or(|net| {
                let mut listed = all.nets.iter();
                !listed.any(|one| one.id == *net)
            }),
        });
        its.map(|(id, name)| NetsRoom {
            id: hex(id),
            name: name.clone(),
            is_here: here.contains(id),
        })
        .collect()
    };
    let machine = |net: &NetId, (id, name): &(MachineId, Label)| {
        let said = all.said.iter().find(|one| one.machine == *id);
        let (is_this, is_on) = (*id == this, online.contains(id));
        NetMachine {
            name: name.clone(),
            is_this,
            online: is_this || is_on,
            state: state_of(said, net, &all.nets),
            seen: match is_this || is_on {
                true => None,
                false => seen(&group, *id, said),
            },
            is_off: all.off.contains(&(net.clone(), *id)),
        }
    };
    let line = |net: &NetInfo| NetLine {
        name: net.name.clone(),
        id: net.id.clone(),
        rooms: rooms_on(Some(&net.id)),
        machines: all
            .machines
            .iter()
            .map(|one| machine(&net.id, one))
            .collect(),
    };
    let names: BTreeMap<_, _> = all.machines.iter().cloned().collect();
    let said: Vec<_> = all
        .said
        .iter()
        .filter_map(|one| Some((names.get(&one.machine)?.clone(), one.clone())))
        .collect();
    Ok(NetList {
        nets: all.nets.iter().map(line).collect(),
        new: new_nets(&said, &all.nets),
        without: rooms_on(None),
        guest: guest(house),
        moving: group.with(|active| kept::shown(&active.engine))?,
    })
}

/// Rooms of somebody else that this machine is in.
fn guest(house: &House) -> Vec<GuestNet> {
    let one = |room: std::sync::Arc<crate::house::Room>| {
        let (_, name) = room.hub.room()?;
        let net = room.hub.with(|active| {
            let engine = &active.engine;
            let net = engine.room_net().and_then(|net| engine.net_name(net));
            Ok::<_, DaemonError>(engine.is_foreign_room().then_some(net))
        });
        Some(GuestNet {
            room: name,
            net: net.ok()??,
        })
    };
    in_rooms(house).into_iter().filter_map(one).collect()
}

#[cfg(test)]
mod tests;
