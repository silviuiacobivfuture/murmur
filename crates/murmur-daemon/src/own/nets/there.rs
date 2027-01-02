//! A machine that is told to switch, by the one where the Human moved a room. It wants to
//! see the password, and goes back by itself if nobody reaches it, see `control::trial`.

use std::sync::Arc;

use murmur_core::{Label, MachineId};
use murmur_engine::EngineError;
use murmur_proto::{
    ControlReply, NetChange, NetCondition, NetId, PeerNet, PeerOwnAnswer, ProofProblem,
};

use super::{in_step, list, look, step, told};
use crate::{
    DaemonError,
    control::{self, begin_trial, keep_trial},
    house::House,
    hub::{Hub, now},
    human::Proven,
    nets,
    own::rooms::{not_behind, room_here},
};

pub(crate) async fn answer(
    house: &House,
    hub: &Arc<Hub>,
    asker: MachineId,
    ask: PeerNet,
    (proven, next): (Proven, &mut control::Next),
) -> Result<PeerOwnAnswer, DaemonError> {
    let group = house.own.group().ok_or(DaemonError::NoRoom)?;
    if !Arc::ptr_eq(&group, hub) {
        return Err(DaemonError::NoRoom);
    }
    let (net, name, room) = match ask {
        PeerNet::Keep { id } => {
            keep_trial(house, &id, Some(asker))?;
            return Ok(PeerOwnAnswer::Done);
        }
        PeerNet::Switch { net, name, room } => (net, name, room),
    };
    // Anybody who took one machine could cut the others off.
    if !proven.is_password() {
        return Err(ProofProblem::Missing.into());
    }
    not_behind(house)?;
    look(house).await?;
    let name = known_as(&group, &net, name)?;
    match here(&group, &net)? {
        NetCondition::Active => {
            moved(house, &room, &net)?;
            return Ok(PeerOwnAnswer::Done);
        }
        NetCondition::SignedIn => {}
        _ => return Err(nets::no_login(&name, &net)),
    }
    let change = NetChange::Use { net: name };
    let (reply, after) = begin_trial(house, &group, &change, Some(asker)).await?;
    let ControlReply::Trying { id, seconds, .. } = reply else {
        return Err(EngineError::Internal.into());
    };
    moved(house, &room, &net)?;
    *next = Some((house.own.place()?, after));
    Ok(PeerOwnAnswer::Switches { id, seconds })
}

/// The name of a net here, also if the newest list did not arrive yet.
fn known_as(group: &Hub, net: &NetId, name: Label) -> Result<Label, DaemonError> {
    group.update(|engine| {
        let known = match engine.net_name(net) {
            Some(known) => known,
            None => {
                let used = engine.nets().into_iter().map(|net| net.name).collect();
                let name = step::free_name(&name, &used);
                engine.set_net(net.clone(), Some(name.clone()), now())?;
                name
            }
        };
        engine.set_allowed(net, engine.id(), true, now())?;
        Ok::<_, EngineError>(known)
    })
}

fn here(group: &Hub, net: &NetId) -> Result<NetCondition, DaemonError> {
    group.with(|active| {
        let engine = &active.engine;
        let said = told::known(engine)?;
        let mine = said.iter().find(|one| one.machine == engine.id());
        Ok::<_, DaemonError>(list::state_of(mine, net, &engine.nets()))
    })
}

/// The entry of the move may still be on its way when this machine is on the other net.
fn moved(house: &House, room: &[u8; 16], net: &NetId) -> Result<(), DaemonError> {
    in_step(house, true)?;
    let room = match room_here(house, *room) {
        Ok(room) => room,
        // It is the machine that matters. The room hears of it from others.
        Err(_) => return Ok(()),
    };
    room.hub
        .update(|engine| engine.move_room_to(net.clone(), now()))
}
