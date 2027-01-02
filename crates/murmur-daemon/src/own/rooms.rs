//! Which machine of the Human is in which room, and how one gets into a further room:
//! only while the password is proven, or with a ticket that it signed.

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

use murmur_core::{Label, MachineId};
use murmur_engine::Engine;
use murmur_net::verify_signature;
use murmur_proto::{
    Invitation, Knows, MAX_OWN_MACHINES, OwnRoom, OwnRooms, PeerAnswer, PeerAsked, PeerOwn,
    PeerOwnAnswer, ProofProblem, RoomState, RoomThere, Secret, TICKET_MILLIS, Ticket,
};

use super::{adopt, in_rooms, load, password, save, told};
use crate::{
    DaemonError, InvitationError, OwnError, entering,
    house::{House, Room},
    hub::{Hub, lock, now},
    human::{self, Proven, proven},
    join::Brought,
    login::Compared,
    shared::MAX_AHEAD,
};

/// What each machine of the group said, also about those that left it.
const ROOMS: &str = "own_rooms";
/// Rooms that this machine gets into once one of their machines is on.
const TICKETS: &str = "own_tickets";

/// Which machine of the group has which key in a room.
pub(crate) fn by_room_key(engine: &Engine) -> Result<BTreeMap<MachineId, MachineId>, DaemonError> {
    let known = known(engine)?.into_iter();
    let all = known.flat_map(|one| {
        let machine = one.machine;
        one.rooms
            .into_iter()
            .map(move |room| (room.machine, machine))
    });
    Ok(all.collect())
}

/// Each machine of the group, a room that it is in, and its key there.
pub(crate) fn rooms_of(
    engine: &Engine,
) -> Result<Vec<(MachineId, [u8; 16], MachineId)>, DaemonError> {
    let all = known(engine)?.into_iter().flat_map(|one| {
        let rooms = one.rooms.into_iter();
        rooms.map(move |room| (one.machine, room.id, room.machine))
    });
    Ok(all.collect())
}

pub(super) fn known(engine: &Engine) -> Result<Vec<OwnRooms>, DaemonError> {
    load(engine, ROOMS)
}

fn tickets(engine: &Engine) -> Result<Vec<Ticket>, DaemonError> {
    let mut all: Vec<Ticket> = load(engine, TICKETS)?;
    all.retain(|ticket| ticket.until > now());
    Ok(all)
}

/// The rooms of this machine, as it tells the others.
fn own(house: &House) -> Vec<OwnRoom> {
    let room = |room: Arc<Room>| {
        let (id, name) = room.hub.room()?;
        let is_own = room.hub.with(|active| {
            // Not before the log arrived, or it would say something wrong.
            let engine = &active.engine;
            Ok::<_, DaemonError>(
                engine
                    .is_member(engine.id())
                    .then(|| !engine.is_foreign_room()),
            )
        });
        Some(OwnRoom {
            id,
            name,
            is_own: is_own.ok()??,
            machine: room.hub.key.id(),
        })
    };
    in_rooms(house).into_iter().filter_map(room).collect()
}

/// Notes what this machine and the others are in.
pub(super) fn note(house: &House) -> Result<(), DaemonError> {
    let group = house.own.group().ok_or(DaemonError::NoRoom)?;
    let (rooms, heard) = (own(house), told::heard_with(&group));
    group.with(|active| {
        let engine = &active.engine;
        let before = known(engine)?;
        let mut all: BTreeMap<_, _> = before
            .iter()
            .map(|one| (one.machine, one.clone()))
            .collect();
        let id = engine.id();
        if all.get(&id).is_none_or(|one| one.rooms != rooms) {
            let mine = OwnRooms {
                machine: id,
                at: now(),
                rooms,
            };
            all.insert(id, mine);
        }
        for (from, facts) in heard {
            for one in facts.machines {
                // Each speaks for itself. Of others it says only what is new.
                let is_newer = |held: &OwnRooms| match one.machine == from {
                    true => *held != one,
                    false => one.at > held.at,
                };
                let is_wanted = one.machine != id
                    && one.at <= now() + MAX_AHEAD
                    && engine.is_member(one.machine)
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
            false => save(engine, ROOMS, &all),
        }
    })
}

/// Every room of the Human's machines.
pub(super) fn list(house: &House) -> Result<Vec<RoomThere>, DaemonError> {
    let group = house.own.group().ok_or(OwnError::NoPassword)?;
    let online: BTreeSet<_> = lock(&group.links).keys().copied().collect();
    let here: BTreeSet<_> = in_rooms(house)
        .iter()
        .filter_map(|room| room.hub.room_id())
        .collect();
    group.with(|active| {
        let engine = &active.engine;
        let names: BTreeMap<_, _> = engine.machines().into_iter().collect();
        let tickets = tickets(engine)?;
        let mut rooms: BTreeMap<[u8; 16], RoomThere> = BTreeMap::new();
        for one in known(engine)? {
            let Some(name) = names.get(&one.machine) else {
                continue;
            };
            for room in one.rooms {
                let waits = tickets
                    .iter()
                    .find(|ticket| ticket.rooms.contains(&room.id));
                let found = rooms.entry(room.id).or_insert_with(|| RoomThere {
                    id: room.id,
                    name: room.name,
                    is_own: room.is_own,
                    machines: Vec::new(),
                    state: match waits {
                        _ if here.contains(&room.id) => RoomState::Here,
                        Some(ticket) => RoomState::Waits {
                            until: ticket.until,
                        },
                        None => RoomState::Away,
                    },
                });
                found.machines.push(name.clone());
                if found.state == RoomState::Away && online.contains(&one.machine) {
                    found.state = RoomState::Open;
                }
            }
        }
        // Left here a moment ago.
        rooms.retain(|id, room| *id != [0; 16] && !room.machines.is_empty());
        Ok::<_, DaemonError>(rooms.into_values().collect())
    })
}

/// The machines of a room that are on.
fn there(group: &Hub, room: [u8; 16]) -> Result<Vec<MachineId>, DaemonError> {
    let online: BTreeSet<_> = lock(&group.links).keys().copied().collect();
    let known = group.with(|active| known(&active.engine))?;
    let is_in = |one: &OwnRooms| one.rooms.iter().any(|it| it.id == room);
    let found = known
        .into_iter()
        .filter(|one| online.contains(&one.machine) && is_in(one));
    Ok(found.map(|one| one.machine).collect())
}

/// As `there`, for the ID as screens have it.
pub(crate) fn machines_in(group: &Hub, room: &str) -> Result<Vec<MachineId>, DaemonError> {
    let known = group.with(|active| known(&active.engine))?;
    let mut rooms = known.iter().flat_map(|one| &one.rooms);
    match rooms.find(|one| crate::house::hex(&one.id) == room) {
        Some(room) => there(group, room.id),
        None => Ok(Vec::new()),
    }
}

/// Goes into rooms, now or once one of their machines is on.
pub(super) async fn enter(
    house: &Arc<House>,
    rooms: Vec<[u8; 16]>,
    password: Secret,
    compared: &Compared,
) -> Result<Vec<RoomThere>, DaemonError> {
    let typed = password::typed(house, password.clone()).await?;
    let group = house.own.group().ok_or(OwnError::NoPassword)?;
    let (mut failed, mut waiting) = (BTreeMap::new(), Vec::new());
    // Not those that this machine is in already.
    let here: BTreeSet<_> = in_rooms(house)
        .iter()
        .filter_map(|room| room.hub.room_id())
        .collect();
    let asked = rooms.iter().filter(|id| !here.contains(*id)).count();
    for room in rooms {
        let asked = PeerOwn::Enter { room };
        let shown = Some((Knows::Password, password.clone()));
        match go(house, &group, room, asked, shown).await {
            Ok(true) => {}
            Ok(false) => waiting.push(room),
            Err(error) => _ = failed.insert(room, error.failure()),
        }
    }
    if !waiting.is_empty() {
        let mut ticket = Ticket {
            machine: group.key.id(),
            key: typed.signer.id(),
            rooms: waiting,
            until: now() + TICKET_MILLIS,
            signature: Vec::new(),
        };
        ticket.signature = typed.signer.sign(&ticket.bytes())?.to_vec();
        group.with(|active| {
            let mut all = tickets(&active.engine)?;
            all.push(ticket);
            save(&active.engine, TICKETS, &all)
        })?;
    }
    if failed.len() < asked {
        compared.note(&typed);
    }
    note(house)?;
    let mut all = list(house)?;
    for room in &mut all {
        if let Some(failure) = failed.remove(&room.id) {
            room.state = RoomState::Failed(failure);
        }
    }
    Ok(all)
}

/// `false` if none of its machines is on.
async fn go(
    house: &Arc<House>,
    group: &Hub,
    room: [u8; 16],
    asked: PeerOwn,
    shown: Option<(Knows, Secret)>,
) -> Result<bool, DaemonError> {
    if in_rooms(house)
        .iter()
        .any(|one| one.hub.room_id() == Some(room))
    {
        return Ok(true);
    }
    let asked = PeerAsked::Own(asked);
    let mut problem = None;
    for machine in there(group, room)? {
        let answer = match human::ask(group, machine, &asked, shown.clone()).await {
            Ok(answer) => answer,
            Err(human::Unheard::Away) => continue,
            Err(human::Unheard::Other(error)) => {
                problem = Some(error);
                continue;
            }
        };
        let PeerAnswer::Own(PeerOwnAnswer::Come(code)) = answer else {
            continue;
        };
        let invitation: Invitation = code.0.parse().map_err(|_| InvitationError::Invalid)?;
        let name = group
            .machine_name(group.key.id())
            .ok_or(DaemonError::NoRoom)?;
        let brought = Brought {
            proven: group.with(|active| proven(&active.engine))?,
            before: None,
        };
        entering::accept(house, (invitation, Some(brought)), name, true).await?;
        return Ok(true);
    }
    problem.map_or(Ok(false), Err)
}

/// Uses what was signed when somebody logged in here.
pub(super) async fn use_tickets(house: &Arc<House>) {
    let Some(group) = house.own.group() else {
        return;
    };
    let Ok(open) = group.with(|active| tickets(&active.engine)) else {
        return;
    };
    for ticket in open {
        for room in ticket.rooms.clone() {
            let Ok(Some(machine)) = there(&group, room).map(|all| all.first().copied()) else {
                continue;
            };
            if !house.own.may_try(machine, room) {
                continue;
            }
            let ticket = ticket.clone();
            let asked = PeerOwn::EnterLater { room, ticket };
            if let Ok(true) = go(house, &group, room, asked, None).await {
                let _ = used(&group, room);
            }
        }
    }
}

fn used(group: &Hub, room: [u8; 16]) -> Result<(), DaemonError> {
    group.with(|active| {
        let mut all = tickets(&active.engine)?;
        // What is signed has to stay as it is, so one with several rooms stays until
        // all are done. A room that this machine is in is skipped.
        all.retain(|ticket| ticket.rooms != [room]);
        save(&active.engine, TICKETS, &all)
    })
}

pub(super) fn room_here(house: &House, id: [u8; 16]) -> Result<Arc<Room>, DaemonError> {
    let mut rooms = in_rooms(house).into_iter();
    let found = rooms.find(|room| room.hub.room_id() == Some(id));
    found.ok_or_else(|| OwnError::NotInRoom.into())
}

/// Lets a machine of the Human into a room of this one.
pub(super) async fn let_in(
    house: &House,
    room: [u8; 16],
    shown: Proven,
) -> Result<PeerOwnAnswer, DaemonError> {
    if !shown.is_password() {
        return Err(ProofProblem::Missing.into());
    }
    not_behind(house)?;
    adopt::come(&*room_here(house, room)?).await
}

/// This machine heard that the password changed, but only knows the one of before.
pub(super) fn not_behind(house: &House) -> Result<(), DaemonError> {
    match told::info(house).is_behind {
        true => Err(OwnError::Behind.into()),
        false => Ok(()),
    }
}

pub(super) async fn let_in_later(
    house: &House,
    machine: MachineId,
    room: [u8; 16],
    ticket: &Ticket,
) -> Result<PeerOwnAnswer, DaemonError> {
    not_behind(house)?;
    let group = house.own.group().ok_or(DaemonError::NoRoom)?;
    let key = group.with(|active| password::key(&active.engine))?;
    let signature = ticket.signature.as_slice().try_into();
    let is_good = ticket.machine == machine
        && key == Some(ticket.key)
        && ticket.rooms.contains(&room)
        && (now()..=now() + TICKET_MILLIS).contains(&ticket.until)
        && signature.is_ok_and(|it| verify_signature(ticket.key, &ticket.bytes(), it));
    if !is_good {
        return Err(ProofProblem::Missing.into());
    }
    adopt::come(&*room_here(house, room)?).await
}

/// The rooms of this machine in which another one is, by what that one said. A key that
/// two machines claim is of neither, so that nobody can have others removed.
pub(super) fn shared_with(
    group: &Hub,
    machine: MachineId,
) -> Result<Vec<([u8; 16], Label, MachineId)>, DaemonError> {
    let known = group.with(|active| known(&active.engine))?;
    let claims = |id: &[u8; 16], key: MachineId| {
        let all = known.iter().flat_map(|one| &one.rooms);
        all.filter(|room| room.id == *id && room.machine == key)
            .count()
    };
    let its = known
        .iter()
        .filter(|one| one.machine == machine)
        .flat_map(|one| &one.rooms);
    let its = its.filter(|room| claims(&room.id, room.machine) == 1);
    Ok(its
        .map(|room| (room.id, room.name.clone(), room.machine))
        .collect())
}
