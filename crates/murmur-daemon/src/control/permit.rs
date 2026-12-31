//! One yes for all that the Human's other machines may do on one machine, and what is
//! open on each. The three parts stay what they are: `human` decides about each of them,
//! with a proof of its own.

use std::{sync::Arc, time::Duration};

use murmur_core::{Label, MachineId};
use murmur_proto::{Allowed, Area, ControlReply, Permit, Permits, Permitted, Secret, StartFolders};
use tokio::{task::JoinSet, time::timeout};

use super::Target;
use crate::{
    DaemonError,
    clients::By,
    house::House,
    hub::{Active, Hub},
    human::{self, Shown},
    profile::{OFFERED, Profile},
    ssh, start,
};

/// A machine that says nothing must not hold up the others.
const PATIENCE: Duration = Duration::from_secs(12);

/// What the Human wants for some parts.
pub(super) struct Wish {
    pub(super) parts: Vec<Area>,
    pub(super) folders: Option<StartFolders>,
    pub(super) password: Option<Secret>,
}

pub(super) fn allowed(hub: &Hub, area: Area) -> Result<Allowed, DaemonError> {
    hub.with(|active| {
        let engine = &active.engine;
        Ok::<_, DaemonError>(match human::is_open(engine, area)? {
            true => Allowed::Yes,
            false if human::is_paused(engine, area)? => Allowed::Paused,
            false => Allowed::No,
        })
    })
}

/// Of this machine.
pub(super) fn own(hub: &Hub) -> Result<Permits, DaemonError> {
    let machine = hub.machine_name(hub.key.id()).ok_or(DaemonError::NoRoom)?;
    let part = |area| Ok(Permit::new(machine.as_str(), area, allowed(hub, area)?));
    let parts = Area::ALL.into_iter().map(part);
    Ok(Permits {
        parts: parts.collect::<Result<_, DaemonError>>()?,
        is_this: true,
        machine,
        problem: None,
    })
}

/// Of all machines of the Human in this room.
pub(super) async fn all(hub: &Arc<Hub>) -> Result<ControlReply, DaemonError> {
    let own_id = hub.key.id();
    let others: Vec<(MachineId, Label)> = hub.with(|active| {
        let engine = &active.engine;
        let machines = engine.machines().into_iter();
        let is_other = |(id, _): &(MachineId, Label)| *id != own_id && engine.is_same_human(*id);
        Ok::<_, DaemonError>(machines.filter(is_other).collect())
    })?;
    let mut asked = JoinSet::new();
    for (id, name) in others {
        let (hub, target) = (hub.clone(), Target { id, name });
        asked.spawn(async move {
            let name = target.name.clone();
            let answer = timeout(PATIENCE, there(&hub, &target)).await;
            let problem = |error: DaemonError| Permits {
                machine: name,
                is_this: false,
                parts: Vec::new(),
                problem: Some(error.failure()),
            };
            match answer {
                Ok(Ok(found)) => found,
                Ok(Err(error)) => problem(error),
                Err(_) => problem(target.away()),
            }
        });
    }
    let mut machines = asked.join_all().await;
    machines.sort_by(|a, b| a.machine.cmp(&b.machine));
    machines.insert(0, own(hub)?);
    Ok(ControlReply::Permits { machines })
}

async fn there(hub: &Hub, target: &Target) -> Result<Permits, DaemonError> {
    let reply = target.ask(hub, murmur_proto::PeerControl::Permits, None);
    let reply = reply.await.map_err(|error| error.or_away(target.away()))?;
    let ControlReply::Permits { mut machines } = reply else {
        return Err(murmur_net::NetError::Incompatible.into());
    };
    let found = machines.pop();
    let found = found.ok_or(murmur_net::NetError::Incompatible)?;
    // What it is called here, and the words of this machine, whatever that one says.
    let parts = found.parts.into_iter();
    let parts = parts.map(|one| Permit::new(target.name.as_str(), one.part, one.allowed));
    Ok(Permits {
        parts: parts.collect(),
        machine: target.name.clone(),
        is_this: false,
        problem: None,
    })
}

/// Says yes or no for `target`, for one part after the other. The reply says what
/// became of each.
pub(super) async fn set(
    house: &House,
    hub: &Hub,
    target: &Target,
    allow: bool,
    wish: Wish,
    by: &By,
) -> Result<ControlReply, DaemonError> {
    let is_here = target.is_here(hub);
    let mut done = Vec::new();
    for part in Area::ALL {
        if !wish.parts.is_empty() && !wish.parts.contains(&part) {
            continue;
        }
        let result = match (allow, is_here) {
            (true, true) => open(house, hub, part, wish.folders.clone(), by).await,
            (true, false) => open_there(hub, target, part, &wish, by).await,
            (false, true) => close(house, part),
            (false, false) => human::forbid_there(hub, target.id, part)
                .await
                .map_err(|error| error.or_away(target.away())),
        };
        let problem = match result {
            Ok(()) => None,
            // The PIN or the password is wrong or missing. More tries would only count.
            Err(error @ (DaemonError::Proof(_) | DaemonError::Pair(_) | DaemonError::Locked)) => {
                return Err(error);
            }
            Err(error) => Some(error.failure()),
        };
        done.push(Permitted { part, problem });
        if !is_here && !target.is_online(hub) {
            return Err(target.away());
        }
    }
    if is_here && allow {
        answered(house, hub)?;
    }
    Ok(ControlReply::Permitted { parts: done })
}

async fn open(
    house: &House,
    hub: &Hub,
    part: Area,
    folders: Option<StartFolders>,
    by: &By,
) -> Result<(), DaemonError> {
    let shown = Shown::Here(by);
    match part {
        Area::Control => human::allow(house, hub, part, shown, None).await,
        Area::Starts => start::allow(house, hub, shown, None, folders).await,
        Area::Ssh => ssh::allow(house, hub, shown, None, None).await,
    }
}

fn close(house: &House, part: Area) -> Result<(), DaemonError> {
    match part {
        Area::Control => human::forbid(house, part),
        Area::Starts => start::forbid(house),
        Area::Ssh => ssh::forbid(house),
    }
}

async fn open_there(
    hub: &Hub,
    target: &Target,
    part: Area,
    wish: &Wish,
    by: &By,
) -> Result<(), DaemonError> {
    let pin = human::carried(hub, part, by)?;
    let folders = wish.folders.clone().filter(|_| part == Area::Starts);
    let secrets = (pin, None, wish.password.clone());
    human::allow_there(hub, target.id, part, secrets, (None, folders))
        .await
        .map_err(|error| error.or_away(target.away()))
}

/// The offer for this machine was seen, so it does not come again.
pub(super) fn answered(house: &House, hub: &Hub) -> Result<(), DaemonError> {
    let offered = &hub.fleet.control.offered;
    if !offered.load(std::sync::atomic::Ordering::Relaxed) {
        house.profile()?.save(OFFERED, &true)?;
        offered.store(true, std::sync::atomic::Ordering::Relaxed);
        for room in house.rooms() {
            room.hub.changed();
        }
    }
    Ok(())
}

pub(super) fn was_answered(profile: &Profile) -> bool {
    profile.load(OFFERED).ok().flatten().unwrap_or(false)
}

/// Whether it is time to ask the Human about this machine. Without a PIN there is
/// nothing to say yes to.
pub(crate) fn is_due(hub: &Hub, active: &Active) -> Result<bool, DaemonError> {
    let engine = &active.engine;
    let was = hub
        .fleet
        .control
        .offered
        .load(std::sync::atomic::Ordering::Relaxed);
    if was || crate::guard::stored_pin(engine)?.1.is_none() || crate::hub::is_removed(engine) {
        return Ok(false);
    }
    for area in Area::ALL {
        if !human::is_open(engine, area)? {
            return Ok(true);
        }
    }
    Ok(false)
}
