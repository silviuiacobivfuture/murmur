//! The machines of the Human as a group of their own, beside the rooms. It holds the one
//! password of murmur, and knows which machine is in which room.
//!
//! It is built like a room, with a log, keys and removal of its own, but no list shows
//! it and nobody finds it who does not know its ID. It is in a folder that 0.6.0 does not
//! look at, so going back to that version works.
//!
//! `password` keeps and changes the password, `adopt` begins the group with the password
//! of a room and brings groups together, `rooms` lets a machine into further rooms,
//! `enter` logs a machine in, `lost` is for a machine or a password that is gone, and
//! `nets` is the one list of nets, and `told` is what other machines and screens see of all that.

mod adopt;
mod alike;
mod enter;
mod folder;
mod lost;
mod nets;
pub(crate) mod password;
mod rooms;
mod told;

use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use murmur_core::MachineId;
use murmur_engine::Engine;
use murmur_net::Peer;
use murmur_proto::{Activity, LoginAsk, LoginReply, OwnRooms, PeerOwn, PeerOwnAnswer, Reply};
use serde::{Serialize, de::DeserializeOwned};
use tokio::{sync::Mutex as AsyncMutex, task::block_in_place, time::sleep};

pub(crate) use self::{
    adopt::carry_over,
    enter::{find, found_here},
    nets::{
        answer as answer_net, change as change_nets, follow as follow_room, is_ours as is_our_net,
    },
    rooms::{by_room_key, machines_in, rooms_of},
    told::{State, facts, info, was_told},
};
#[cfg(test)]
pub(crate) use self::{adopt::move_during, nets::in_step as nets_in_step};
use crate::{
    DaemonError, backup,
    house::{House, Room},
    hub::{Hub, lock},
    human::Proven,
    log,
    login::Compared,
    plane, router, shared,
};

pub(crate) const FOLDER: &str = "own";
/// Several things often change at once.
const CALM: Duration = Duration::from_millis(100);
/// For what depends on the time only.
const LOOK: Duration = Duration::from_secs(30);
const SOON: Duration = Duration::from_secs(3);

#[derive(Default)]
pub(crate) struct Own {
    /// The one in use is the first. A second one is there while this machine goes to
    /// another group.
    places: Mutex<Vec<Arc<Room>>>,
    /// Held while the group or the password changes.
    alone: AsyncMutex<()>,
    /// Something is to be tried again soon.
    has_failed: AtomicBool,
    /// Until when a machine is not asked for something again.
    tried: Mutex<HashMap<(MachineId, [u8; 16]), Instant>>,
    /// The backups of this machine, and the copies that its others leave here.
    pub(crate) backup: backup::State,
    nets: nets::State,
}

impl Own {
    /// Its hub is in no room until there is a password.
    pub(crate) fn hub(&self) -> Option<Arc<Hub>> {
        lock(&self.places).first().map(|place| place.hub.clone())
    }

    /// `None` until there is a password.
    pub(crate) fn group(&self) -> Option<Arc<Hub>> {
        self.hub().filter(|hub| hub.is_in_room())
    }

    fn place(&self) -> Result<Arc<Room>, DaemonError> {
        lock(&self.places)
            .first()
            .cloned()
            .ok_or(DaemonError::NoRoom)
    }

    pub(crate) fn places(&self) -> Vec<Arc<Room>> {
        lock(&self.places).clone()
    }

    /// The machine was there, but did not answer.
    fn try_soon(&self, machine: MachineId, about: [u8; 16]) {
        lock(&self.tried).insert((machine, about), Instant::now() + SOON);
        self.has_failed.store(true, Ordering::Relaxed);
    }

    /// Whether to ask a machine for something now. At most once a minute.
    fn may_try(&self, machine: MachineId, about: [u8; 16]) -> bool {
        const PAUSE: Duration = Duration::from_secs(60);
        let mut tried = lock(&self.tried);
        let now = Instant::now();
        tried.retain(|_, until| now < *until);
        let is_new = !tried.contains_key(&(machine, about));
        if is_new {
            tried.insert((machine, about), now + PAUSE);
        }
        is_new
    }
}

/// The hub that keeps the password for a room: that of the group. `None` if there is no
/// group, or if this is it.
pub(crate) fn keeper(hub: &Hub) -> Option<Arc<Hub>> {
    let group = hub.fleet.house()?.own.group()?;
    (!std::ptr::eq(Arc::as_ptr(&group), hub)).then_some(group)
}

/// Does something where the password is kept. Two groups can become one meanwhile, and
/// then it is the other one.
pub(crate) fn where_kept<T>(
    hub: &Hub,
    action: impl Fn(&Hub) -> Result<T, DaemonError>,
) -> Result<T, DaemonError> {
    loop {
        let keeper = keeper(hub);
        let used = keeper.as_deref().unwrap_or(hub);
        match action(used) {
            Err(DaemonError::NoRoom) if is_replaced(hub, used) => {}
            result => return result,
        }
    }
}

/// Whether the password of a room is kept somewhere else than it was.
pub(crate) fn is_replaced(hub: &Hub, used: &Hub) -> bool {
    keeper(hub).is_some_and(|now| !std::ptr::eq(Arc::as_ptr(&now), used))
}

/// The key in the group of a machine of the Human, by the one that it has in a room. `None`
/// for a machine of somebody else, or if there is no group.
pub(crate) fn in_group(house: &House, machine: MachineId) -> Option<MachineId> {
    let group = house.own.group()?;
    let known = group.with(|active| rooms::known(&active.engine)).ok()?;
    let is_it = |one: &&OwnRooms| one.rooms.iter().any(|room| room.machine == machine);
    known.iter().find(is_it).map(|one| one.machine)
}

/// Whether a machine was taken out of the group.
pub(crate) fn is_gone(group: &Hub, machine: MachineId) -> bool {
    let is_in = group.with(|active| Ok::<_, DaemonError>(active.engine.is_member(machine)));
    !is_in.unwrap_or(true)
}

/// The same for whoever holds the lock of the hub.
pub(crate) fn is_place(hub: &Hub) -> bool {
    let place = hub.fleet.house().and_then(|house| house.own.hub());
    place.is_some_and(|place| std::ptr::eq(Arc::as_ptr(&place), hub))
}

/// The same also for the group that this machine just goes to. Others tell it there at once
/// what they tell only once.
pub(crate) fn is_or_will_be_place(hub: &Hub) -> bool {
    let places = hub.fleet.house().map(|house| house.own.places());
    let mut places = places.into_iter().flatten();
    places.any(|place| std::ptr::eq(Arc::as_ptr(&place.hub), hub))
}

/// Whether this hub is the group of the Human's machines. It looks into the hub, so who holds
/// its engine asks `is_place`: there it is in a room, and the lock would wait for itself.
pub(crate) fn is_group(hub: &Hub) -> bool {
    let house = hub.fleet.house();
    let group = house.and_then(|house| house.own.group());
    group.is_some_and(|group| std::ptr::eq(Arc::as_ptr(&group), hub))
}

/// Opens the group, and begins it with the password of a room if there is none yet.
pub(crate) async fn open(house: &Arc<House>) -> Result<(), DaemonError> {
    let folder = block_in_place(|| folder::kept(house))?;
    let place = match folder {
        Some(folder) => house.open_own(&folder).await?,
        None => house.open_own(&folder::new(house)).await?,
    };
    lock(&house.own.places).push(place);
    adopt::begin(house).await?;
    told::refresh(house)?;
    house.spawn(backup::run(house.clone()));
    house.spawn(nets::run(house.clone()));
    plane::settle(house)
}

/// Right after this machine entered a room, so that whoever asks next finds a password.
pub(crate) async fn entered(house: &House) -> Result<(), DaemonError> {
    let _alone = house.own.alone.lock().await;
    adopt::begin(house).await?;
    told::refresh(house)
}

/// Keeps the group, the rooms and the password in step for as long as murmur runs.
pub(crate) async fn run(house: Arc<House>) {
    let mut changes = house.first().hub.fleet.changes.subscribe();
    loop {
        changes.borrow_and_update();
        if let Err(error) = step(&house).await {
            house.first().hub.problem(&error);
            sleep(LOOK).await;
        }
        let pause = match house.own.has_failed.swap(false, Ordering::Relaxed) {
            true => SOON,
            false => LOOK,
        };
        tokio::select! {
            changed = changes.changed() => if changed.is_err() { return },
            () = sleep(pause.min(house.timing.forgotten)) => {}
        }
        sleep(CALM).await;
    }
}

async fn step(house: &Arc<House>) -> Result<(), DaemonError> {
    {
        let _alone = house.own.alone.lock().await;
        // `entered` does it afterwards.
        if !house.is_entering() {
            adopt::begin(house).await?;
        }
        adopt::come_together(house).await;
        if house.own.group().is_some() {
            password::believe(house)?;
            lost::settle(house)?;
            rooms::note(house)?;
            nets::note(house)?;
            if nets::in_step(house, false)? {
                house.own.has_failed.store(true, Ordering::Relaxed);
            }
        }
        told::refresh(house)?;
        plane::settle(house)?;
    }
    rooms::use_tickets(house).await;
    Ok(())
}

pub(crate) async fn handle(
    house: &Arc<House>,
    ask: LoginAsk,
    compared: &Compared,
) -> Result<Reply, DaemonError> {
    let reply = match ask {
        LoginAsk::Find => find(house).await?,
        LoginAsk::Join {
            through,
            machine,
            password,
            current,
        } => {
            let passwords = (password, current);
            enter::join(house, through, machine, passwords, compared).await?;
            LoginReply::State(info(house))
        }
        LoginAsk::Rooms => LoginReply::Rooms {
            rooms: rooms::list(house)?,
        },
        LoginAsk::Enter { rooms, password } => LoginReply::Rooms {
            rooms: rooms::enter(house, rooms, password, compared).await?,
        },
        LoginAsk::Remove { machine, password } => {
            let missed = lost::remove(house, &machine, password, compared).await?;
            // It had the keys of Plane, and whoever asked hears of that at once.
            plane::settle(house)?;
            LoginReply::Removed { missed }
        }
        LoginAsk::Forgot { new } => {
            lost::forgot(house, new).await?;
            LoginReply::State(info(house))
        }
        LoginAsk::Stop => {
            lost::stop(house).await?;
            LoginReply::State(info(house))
        }
        LoginAsk::Nets => return nets::show(house).await.map(Reply::Login),
        LoginAsk::NetPreview { room, net, stay } => {
            let preview = nets::preview(house, (&room, &net), &stay).await;
            return preview.map(Reply::Login);
        }
        LoginAsk::IgnoreNet { net } => nets::ignore(house, net).await?,
        // `login` answers them.
        _ => return Err(murmur_engine::EngineError::Internal.into()),
    };
    house.tell_all(&Activity::StatusChanged);
    Ok(Reply::Login(reply))
}

/// For another machine of this Human, in a room or in the group.
pub(crate) async fn answer(
    hub: &Arc<Hub>,
    peer: &Peer,
    ask: PeerOwn,
    proven: Proven,
) -> Result<PeerOwnAnswer, DaemonError> {
    let house = hub.fleet.house().ok_or(DaemonError::NoRoom)?;
    let group = house.own.group().ok_or(DaemonError::NoRoom)?;
    let is_group = Arc::ptr_eq(&group, hub);
    match ask {
        PeerOwn::TakeIn { proof } if !is_group => adopt::take_in(&house, hub, peer, proof).await,
        PeerOwn::Enter { room } if is_group => rooms::let_in(&house, room, proven).await,
        PeerOwn::EnterLater { room, ticket } if is_group => {
            rooms::let_in_later(&house, peer.id, room, &ticket).await
        }
        PeerOwn::Changed { verifier, key } if is_group => {
            password::changed(&house, proven, &verifier, key)?;
            Ok(PeerOwnAnswer::Done)
        }
        PeerOwn::Log(wanted) if is_group => Ok(PeerOwnAnswer::Log(hub.fleet.journal.read(wanted)?)),
        PeerOwn::AgentLog(wanted) if is_group => {
            log::require_open(hub)?;
            Ok(PeerOwnAnswer::Log(hub.fleet.journal.read(wanted)?))
        }
        PeerOwn::Backup(piece) if is_group => {
            let has = backup::keep(&house, hub, peer.id, &piece)?;
            Ok(PeerOwnAnswer::Kept(has))
        }
        PeerOwn::Keep(records) if is_group => Ok(PeerOwnAnswer::Kept(crate::log::keep(
            hub, peer.id, records,
        )?)),
        PeerOwn::Places if is_group => Ok(PeerOwnAnswer::Places(router::targets_here(&house))),
        PeerOwn::HandOn(asked) if is_group => {
            Ok(PeerOwnAnswer::Handed(router::bring(&house, asked).await?))
        }
        PeerOwn::TakeBack { room, entry } if is_group => Ok(PeerOwnAnswer::TakenBack(
            router::take_back(&house, &room, entry)?,
        )),
        // On the wrong connection.
        _ => Err(DaemonError::NoRoom),
    }
}

/// A setting of the group that is not shared.
pub(crate) fn load<T: DeserializeOwned + Default>(
    engine: &Engine,
    name: &str,
) -> Result<T, DaemonError> {
    Ok(shared::load::<T>(engine, name)?
        .map(|(_, value)| value)
        .unwrap_or_default())
}

pub(crate) fn save<T: Serialize>(
    engine: &Engine,
    name: &str,
    value: &T,
) -> Result<(), DaemonError> {
    shared::save_here(engine, name, value)
}

/// Those that the Human made, and not those they were invited to.
fn own_rooms(house: &House) -> Vec<Arc<Room>> {
    let mut rooms = in_rooms(house);
    rooms.retain(|room| {
        let is_own = room
            .hub
            .with(|active| Ok::<_, DaemonError>(!active.engine.is_foreign_room()));
        is_own.unwrap_or(false)
    });
    rooms
}

fn in_rooms(house: &House) -> Vec<Arc<Room>> {
    let mut rooms = house.rooms();
    rooms.retain(|room| {
        let hub = &room.hub;
        hub.is_in_room() && !hub.is_removed() && !hub.is_leaving.load(Ordering::Relaxed)
    });
    rooms
}
