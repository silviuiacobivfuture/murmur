//! Changes the list, with the password that was checked before.

use std::{sync::Arc, time::Duration};

use murmur_core::{Label, MachineId};
use murmur_engine::EngineError;
use murmur_proto::{NetChange, NetId, Secret};
use tokio::time::{Instant, sleep};

use super::{in_step, look, moving, told};
use crate::{
    DaemonError, NetsError, OwnError,
    house::House,
    hub::{Hub, lock, now},
    nets,
    own::{in_rooms, own_rooms, rooms},
    requests::After,
};

/// How long the log of a group may take to come.
const ARRIVES: Duration = Duration::from_secs(5);

/// Whether the log of the group is here. A machine that just came into it has an empty one
/// for a moment. If it was stopped just then, and the others are on another net now, it
/// stays empty. Then only the room knows the way there, and the list learns of it later.
async fn has_arrived(house: &House) -> bool {
    let until = Instant::now() + ARRIVES;
    loop {
        let is_in = house.own.group().is_some_and(|group| {
            let is_in = group.with(|active| {
                let engine = &active.engine;
                Ok::<_, DaemonError>(engine.is_member(engine.id()))
            });
            is_in.unwrap_or(false)
        });
        if is_in || Instant::now() >= until {
            return is_in;
        }
        sleep(Duration::from_millis(50)).await;
    }
}

/// Whether the one list is meant, and not that of a room.
pub(crate) async fn is_ours(house: &House, hub: &Hub, change: &NetChange) -> bool {
    is_meant(house, hub, change)
        && (matches!(
            change,
            NetChange::MoveRoom { .. } | NetChange::MoveBack | NetChange::AddFound { .. }
        ) || has_arrived(house).await)
}

fn is_meant(house: &House, hub: &Hub, change: &NetChange) -> bool {
    let Some(group) = house.own.group() else {
        return false;
    };
    let is_foreign = hub
        .with(|active| Ok::<_, DaemonError>(active.engine.is_foreign_room()))
        .unwrap_or(false);
    match change {
        NetChange::MoveRoom { .. } | NetChange::MoveBack | NetChange::AddFound { .. } => true,
        // A guest knows the net of the room, and perhaps has no name of their own for it.
        NetChange::Use { net } => {
            let known = group.with(|active| active.engine.find_net(net));
            known.is_ok()
        }
        _ => !is_foreign,
    }
}

/// A machine by its name among the Human's, or by the one that it has in the room.
fn machine(house: &House, group: &Hub, hub: &Hub, name: &Label) -> Result<MachineId, DaemonError> {
    let all = group.with(|active| Ok::<_, DaemonError>(active.engine.machines()))?;
    if let Some((id, _)) = all.iter().find(|(_, known)| known == name) {
        return Ok(*id);
    }
    let in_room = hub.with(|active| active.engine.own_machine(name)).ok();
    in_room
        .and_then(|id| crate::own::in_group(house, id))
        .ok_or_else(|| EngineError::UnknownMachine(name.clone()).into())
}

/// Whether a room of the Human is on this net, on any machine that said so.
fn is_used(house: &House, group: &Hub, net: &NetId) -> Result<bool, DaemonError> {
    let here = own_rooms(house).iter().any(|room| is_on(&room.hub, net));
    let there =
        group.with(|active| {
            let engine = &active.engine;
            let own: Vec<_> = rooms::known(engine)?
                .into_iter()
                .filter(|one| engine.is_member(one.machine))
                .flat_map(|one| one.rooms)
                .filter(|room| room.is_own)
                .map(|room| room.id)
                .collect();
            // This machine knows the net of its own rooms better.
            let mine: Vec<_> = in_rooms(house)
                .iter()
                .filter_map(|room| room.hub.room_id())
                .collect();
            let mut nets = told::known(engine)?.into_iter().flat_map(|one| one.rooms);
            Ok::<_, DaemonError>(nets.any(|room| {
                room.net == *net && own.contains(&room.room) && !mine.contains(&room.room)
            }))
        })?;
    Ok(here || there)
}

fn is_on(hub: &Hub, net: &NetId) -> bool {
    let its = hub.with(|active| Ok::<_, DaemonError>(active.engine.room_net() == Some(net)));
    its.unwrap_or(false)
}

/// Adds a net that another machine, or this one, is signed in to.
fn add_found(house: &House, group: &Hub, net: NetId, name: Label) -> Result<(), DaemonError> {
    let there: Vec<_> = group.with(|active| {
        let engine = &active.engine;
        let all = told::known(engine)?.into_iter();
        let is_in = |one: &murmur_proto::OwnNets| {
            let signed_in = one.signed_in.iter().filter_map(murmur_proto::SignedIn::id);
            engine.is_member(one.machine)
                && (one.active.contains(&net) || signed_in.into_iter().any(|id| id == net))
        };
        Ok::<_, DaemonError>(all.filter(is_in).map(|one| one.machine).collect())
    })?;
    if there.is_empty() {
        return Err(NetsError::NotSeen(net.tailnet).into());
    }
    group.update(|engine| {
        engine.add_net(net.clone(), name, now())?;
        // Where it is used already, the Human does not have to say so again.
        for machine in there {
            engine.set_allowed(&net, machine, true, now())?;
        }
        Ok::<_, EngineError>(())
    })?;
    in_step(house, true).map(|_| ())
}

pub(crate) async fn change(
    house: &House,
    hub: &Arc<Hub>,
    change: NetChange,
    password: Secret,
) -> Result<After, DaemonError> {
    // Two groups can become one meanwhile, and what changes in the one of before is lost.
    let is_long = matches!(
        change,
        NetChange::Use { .. } | NetChange::MoveRoom { .. } | NetChange::MoveBack
    );
    let alone = match is_long {
        true => None,
        false => Some(house.own.alone.lock().await),
    };
    let group = house.own.group().ok_or(OwnError::NoPassword)?;
    // What a room has is in the list before something of it changes.
    in_step(house, true)?;
    match change {
        NetChange::Add { name } => {
            let here = nets::refresh(&group).await;
            let here = here.ok_or(DaemonError::NetUnidentified)?;
            group.update(|engine| engine.name_net(here, name, now()))?;
        }
        NetChange::AddFound { net, name } => add_found(house, &group, net, name)?,
        NetChange::Rename { net, name } => group.update(|engine| {
            let id = engine.find_net(&net)?;
            engine.name_net(id, name, now())
        })?,
        NetChange::Remove { net } => {
            let id = group.with(|active| active.engine.find_net(&net))?;
            if is_used(house, &group, &id)? {
                return Err(EngineError::NetInUse(net).into());
            }
            group.update(|engine| engine.forget_net(&net, now()))?;
        }
        NetChange::Allow {
            net,
            machine: name,
            allowed,
        } => {
            let id = group.with(|active| active.engine.find_net(&net))?;
            let machine = machine(house, &group, hub, &name)?;
            let mut own = own_rooms(house).into_iter();
            // It could not take this back, since the others would not hear it.
            if !allowed && machine == group.key.id() && own.any(|room| is_on(&room.hub, &id)) {
                return Err(EngineError::NetInUse(net).into());
            }
            group.update(|engine| engine.set_allowed(&id, machine, allowed, now()))?;
        }
        NetChange::Move { net } => {
            let id = group.with(|active| active.engine.find_net(&net))?;
            let this = group.key.id();
            group.update(|engine| engine.set_allowed(&id, this, true, now()))?;
            in_step(house, true)?;
            hub.update(|engine| engine.move_room_to(id, now()))?;
        }
        NetChange::Use { net } => {
            return Ok(match nets::switch(&group, &net).await? {
                true => After::Reopen,
                false => After::Nothing,
            });
        }
        NetChange::MoveRoom {
            room,
            net,
            stay,
            mark,
        } => {
            let asked = moving::Asked {
                room: &room,
                net: &net,
                stay: &stay,
                mark: &mark,
            };
            return moving::begin(house, &asked, password).await;
        }
        NetChange::MoveBack => return moving::back(house, password).await,
    }
    in_step(house, true)?;
    drop(alone);
    // Connections begin and end with it.
    for room in in_rooms(house) {
        room.hub.look.notify_one();
    }
    *lock(&house.own.nets.looked) = None;
    look(house).await?;
    Ok(After::Nothing)
}
