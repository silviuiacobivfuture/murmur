//! On which nets each machine of the Human is, as each one says itself.

use std::collections::{BTreeMap, BTreeSet};

use murmur_core::MachineId;
use murmur_engine::Engine;
use murmur_proto::{MAX_OWN_MACHINES, MAX_SIGNED_IN, NetId, OwnNets, RoomNet, SignedIn};

use super::{load, save};
use crate::{
    DaemonError, OwnError,
    house::House,
    hub::{lock, now},
    nets,
    own::{in_rooms, told},
    shared::MAX_AHEAD,
};

/// What each machine said last, also about those that are off.
const NETS: &str = "own_nets";
/// Of this machine only.
const IGNORED: &str = "own_nets_ignored";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Seen {
    active: Vec<NetId>,
    signed_in: Vec<SignedIn>,
    is_told: bool,
}

pub(crate) fn known(engine: &Engine) -> Result<Vec<OwnNets>, DaemonError> {
    load(engine, NETS)
}

/// Asks the Tailscale client of this machine.
pub(super) async fn ask(house: &House) -> Result<(), DaemonError> {
    let group = house.own.group().ok_or(OwnError::NoPassword)?;
    let here = nets::refresh(&group).await;
    let profiles = match house.network.client() {
        Some(client) => client.profiles().await.ok(),
        None => None,
    };
    // Rooms noted for themselves what they saw, before there was one list.
    let mut noted = nets::Known::new();
    for room in in_rooms(house) {
        let its = room.hub.with(|active| nets::noted(&active.engine))?;
        for (net, profile) in its {
            noted.entry(net).or_insert(profile);
        }
    }
    let all = profiles.as_deref().unwrap_or_default();
    let known = group.with(|active| {
        nets::learn(&active.engine, noted)?;
        nets::remember(&active.engine, here.as_ref(), all)
    })?;
    let mut signed_in: BTreeSet<_> = all
        .iter()
        .filter(|profile| !profile.tailnet.is_empty())
        .map(|profile| {
            let its = known
                .iter()
                .find(|(net, id)| **id == profile.id && net.tailnet == profile.tailnet);
            SignedIn {
                tailnet: profile.tailnet.clone(),
                server: its.map(|(net, _)| net.server.clone()),
            }
        })
        .collect();
    signed_in.extend(here.clone().map(SignedIn::from));
    *lock(&house.own.nets.seen) = Some(Seen {
        active: here.into_iter().collect(),
        signed_in: signed_in.into_iter().take(MAX_SIGNED_IN).collect(),
        is_told: profiles.is_some(),
    });
    Ok(())
}

fn room_nets(house: &House) -> Vec<RoomNet> {
    let net = |room: std::sync::Arc<crate::house::Room>| {
        let id = room.hub.room_id()?;
        let net = room
            .hub
            .with(|active| Ok::<_, DaemonError>(active.engine.room_net().cloned()));
        Some(RoomNet {
            room: id,
            net: net.ok()??,
        })
    };
    in_rooms(house).into_iter().filter_map(net).collect()
}

/// It comes from another machine, and is shown and kept here.
fn is_valid(one: &OwnNets) -> bool {
    let fits = |net: &SignedIn| {
        let server = net.server.clone().unwrap_or_else(|| "-".into());
        let tailnet = net.tailnet.clone();
        NetId { server, tailnet }.is_valid()
    };
    one.signed_in.len() <= MAX_SIGNED_IN
        && one.ignored.len() <= MAX_SIGNED_IN
        && one.active.len() <= MAX_SIGNED_IN
        && one.signed_in.iter().chain(&one.ignored).all(fits)
        && one.active.iter().all(NetId::is_valid)
        && one.rooms.iter().all(|room| room.net.is_valid())
}

/// Notes what this machine and the others said.
pub(crate) fn note(house: &House) -> Result<(), DaemonError> {
    let group = house.own.group().ok_or(OwnError::NoPassword)?;
    let (rooms, heard) = (room_nets(house), told::heard_with(&group));
    let seen = lock(&house.own.nets.seen).clone();
    group.with(|active| {
        let engine = &active.engine;
        let before = known(engine)?;
        let mut all: BTreeMap<MachineId, OwnNets> = before
            .iter()
            .map(|one| (one.machine, one.clone()))
            .collect();
        let id = engine.id();
        if let Some(seen) = seen {
            let held = all.get(&id);
            let mine = OwnNets {
                machine: id,
                at: held.map_or(0, |one| one.at),
                active: seen.active,
                signed_in: seen.signed_in,
                is_told: seen.is_told,
                ignored: load(engine, IGNORED)?,
                rooms,
            };
            if held != Some(&mine) {
                all.insert(id, OwnNets { at: now(), ..mine });
            }
        }
        for (from, facts) in heard {
            for one in facts.nets {
                // Each speaks for itself. Of others it says only what is new.
                let is_newer = |held: &OwnNets| match one.machine == from {
                    true => *held != one,
                    false => one.at > held.at,
                };
                let is_wanted = one.machine != id
                    && one.at <= now() + MAX_AHEAD
                    && engine.is_member(one.machine)
                    && is_valid(&one)
                    && all.get(&one.machine).is_none_or(is_newer)
                    && (all.len() < MAX_OWN_MACHINES || all.contains_key(&one.machine));
                if is_wanted {
                    all.insert(one.machine, one);
                }
            }
        }
        let all: Vec<_> = all.into_values().collect();
        match all == before {
            true => Ok(()),
            false => save(engine, NETS, &all),
        }
    })
}

/// The Human does not want this net to be offered as new.
pub(super) fn ignore(engine: &Engine, net: SignedIn) -> Result<(), DaemonError> {
    let mut all: Vec<SignedIn> = load(engine, IGNORED)?;
    if !all.contains(&net) {
        all.push(net);
        // The oldest would be offered again, and nothing worse.
        let over = all.len().saturating_sub(MAX_SIGNED_IN);
        all.drain(..over);
        save(engine, IGNORED, &all)?;
    }
    Ok(())
}
