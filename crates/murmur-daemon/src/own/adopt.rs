//! Begins the group, with the password of a room from before there was one for all, and
//! brings groups together that several machines began at the same time.

use std::sync::Arc;

use murmur_core::{Label, MachineId};
use murmur_engine::EngineError;
use murmur_net::Peer;
use murmur_pair::PairError;
use murmur_proto::{Invitation, PeerAnswer, PeerAsked, PeerOwn, PeerOwnAnswer, Secret};

use super::{
    alike::Alike,
    enter, folder, in_rooms, load, own_rooms,
    password::{self, Typed, mark, shared},
    save, told,
};
use crate::{
    DaemonError, OwnError, defaults,
    guard::{self, blocking},
    house::{House, Room},
    hub::{Hub, lock, now},
    human::{self, proven},
    join::{self, Brought},
    login, page, plane,
    profile::{Enrolment, random},
    shared::{self as setting, PASSWORD},
    trust, web,
};

/// The room that the password is from.
pub(super) const FROM: &str = "password_from";
/// Passwords of other rooms from before, with the names of those. They prove nothing,
/// since any program can create a room. They are here to tell a Human who types one.
const BEFORE: &str = "passwords_before";

/// The name of the group in its own log. No screen shows it.
pub(super) const NAME: &str = "own";

/// The password with which a group begins.
struct Source {
    shared: Vec<u8>,
    proven: Option<Vec<u8>>,
    key: Option<MachineId>,
    /// Anybody could have chosen it.
    is_unproven: bool,
    from: Option<Label>,
    before: Vec<(Label, Vec<u8>)>,
}

/// Does nothing if there is a group, or no password that it could begin with.
pub(super) async fn begin(house: &House) -> Result<(), DaemonError> {
    if house.own.group().is_some() {
        return Ok(());
    }
    match source(house)? {
        Some(source) => found(house, source),
        None => Ok(()),
    }
}

/// Begins one with a password that somebody just typed for that.
pub(super) async fn choose(house: &House, made: Typed) -> Result<(), DaemonError> {
    let source = Source {
        key: Some(made.signer.id()),
        proven: Some(made.verifier.clone()),
        shared: made.verifier,
        is_unproven: false,
        from: None,
        before: Vec::new(),
    };
    found(house, source)
}

/// That of the only own room, or else of the one whose password is the default one of
/// this machine, of the one that keeps the page, or of the oldest one.
fn source(house: &House) -> Result<Option<Source>, DaemonError> {
    let mut all = Vec::new();
    for room in own_rooms(house) {
        let found = room.hub.with(|active| {
            let engine = &active.engine;
            Ok::<_, DaemonError>((
                shared(engine)?,
                proven(engine)?,
                password::key(engine)?,
                active.room_name(),
            ))
        })?;
        // It arrives a moment after this machine joined.
        if let (Some(shared), proven, key, name) = found {
            all.push((room, shared, proven, key, name));
        }
    }
    let default = defaults::password(house)?;
    let page = web::room(house);
    let is_default = |(_, shared, proven, ..): &(_, _, Option<Vec<u8>>, _, _)| {
        default.as_ref() == Some(shared) || default.is_some() && default == *proven
    };
    let place = all.iter().position(is_default);
    let place = place.or_else(|| all.iter().position(|(room, ..)| Arc::ptr_eq(room, &page)));
    if all.is_empty() {
        return Ok(None);
    }
    let (room, shared, proven, key, name) = all.remove(place.unwrap_or(0));
    let is_same = |verifier: &Vec<u8>| *verifier == shared || Some(verifier) == proven.as_ref();
    let before = all.into_iter().filter(|(_, shared, ..)| !is_same(shared));
    Ok(Some(Source {
        is_unproven: guard::is_unproven(&room.hub)?,
        before: before.map(|(_, shared, .., name)| (name, shared)).collect(),
        shared,
        proven,
        key,
        from: Some(name),
    }))
}

/// What this machine is called in its rooms.
fn own_name(house: &House) -> Option<Label> {
    let rooms = in_rooms(house).into_iter();
    let name = |room: Arc<Room>| room.hub.machine_name(room.hub.key.id());
    rooms.filter_map(name).next()
}

fn found(house: &House, source: Source) -> Result<(), DaemonError> {
    let place = house.own.place()?;
    let machine = own_name(house).ok_or(DaemonError::NoRoom)?;
    let enrolment = Enrolment {
        room: random()?,
        name: NAME.parse().map_err(|_| EngineError::Internal)?,
        founder: place.hub.key.id(),
        introducer: None,
        storage_key: random()?,
    };
    let hub = &place.hub;
    join::enter(hub, &place.net, &enrolment, || {
        hub.update(|engine| engine.found(machine, now()))?;
        setting::change_here(hub, PASSWORD, source.shared)?;
        if source.is_unproven {
            guard::mark_unproven(hub)?;
        }
        hub.with(|active| {
            let engine = &active.engine;
            if let Some(proven) = &source.proven {
                password::keep(engine, proven, source.key)?;
            }
            save(engine, FROM, &source.from)?;
            save(engine, BEFORE, &source.before)
        })
    })
}

/// Keeps what a room had before it got the password of the group.
pub(super) fn remember(group: &Hub, room: Label, verifier: Vec<u8>) -> Result<(), DaemonError> {
    group.with(|active| {
        let mut all: Vec<(Label, Vec<u8>)> = load(&active.engine, BEFORE)?;
        all.retain(|(name, _)| *name != room);
        all.push((room, verifier));
        save(&active.engine, BEFORE, &all)
    })
}

/// Says more about a password that is wrong: it can be the one of a room from before.
pub(super) async fn explain(
    house: &House,
    group: &Hub,
    error: DaemonError,
    password: Secret,
) -> DaemonError {
    let is_wrong = matches!(
        error,
        DaemonError::Pair(PairError::Rejected) | DaemonError::Proof(_)
    );
    let known = group.with(|active| load::<Vec<(Label, Vec<u8>)>>(&active.engine, BEFORE));
    let Some(known) = known.ok().filter(|_| is_wrong) else {
        return error;
    };
    let found = blocking(move || {
        for (room, verifier) in known {
            if password::open(verifier, &password).is_ok() {
                return Ok(Some(room));
            }
        }
        Ok(None)
    });
    match found.await {
        Ok(Some(room)) => OwnError::OfRoom {
            room,
            now: told::info(house).from_room,
        }
        .into(),
        _ => error,
    }
}

/// Goes to the group of another machine that has the same password. The one with the
/// lowest ID stays, so all end in the same one.
pub(super) async fn come_together(house: &Arc<House>) {
    let Some((group, (id, _))) = house
        .own
        .group()
        .and_then(|hub| Some((hub.clone(), hub.room()?)))
    else {
        return;
    };
    let Ok(Some(verifier)) = group.with(|active| shared(&active.engine)) else {
        return;
    };
    // Somebody removed it, and it does not come back by itself.
    if group.is_removed() {
        return;
    }
    for room in in_rooms(house) {
        for (machine, facts) in told::heard_with(&room.hub) {
            let is_better = facts.group < id && facts.password == mark(&verifier);
            if !is_better || !house.own.may_try(machine, facts.group) {
                continue;
            }
            match go(house, &room.hub, machine).await {
                Ok(()) => return,
                Err(error) if enter::is_over_soon(&error) => {
                    house.own.try_soon(machine, facts.group);
                }
                // It is asked again in a minute.
                Err(_) => {}
            }
        }
    }
}

async fn go(house: &Arc<House>, hub: &Hub, machine: MachineId) -> Result<(), DaemonError> {
    let peer = lock(&hub.links).get(&machine).map(|link| link.peer.clone());
    let peer = peer.ok_or(DaemonError::NoRoom)?;
    let before = house.own.group().ok_or(DaemonError::NoRoom)?;
    let alike = Alike::new(&before, hub, &peer)?;
    let proof = alike.proof(hub.key.id(), "");
    let asked = PeerAsked::Own(PeerOwn::TakeIn { proof });
    let answer = human::ask(hub, machine, &asked, None).await;
    let answer = answer.map_err(|error| error.or_away(DaemonError::NoRoom))?;
    let PeerAnswer::Own(PeerOwnAnswer::Taken { code, proof }) = answer else {
        return Err(EngineError::Internal.into());
    };
    // Any machine of the room can repeat the mark, and would get this one into its group.
    if !alike.is_right(machine, &code.0, proof) {
        return Err(OwnError::OtherPassword.into());
    }
    let invitation: Invitation = code
        .0
        .parse()
        .map_err(|_| crate::InvitationError::Invalid)?;
    let name = own_name(house).ok_or(DaemonError::NoRoom)?;
    let come = async |place: Arc<Room>| {
        // The password is known here, and is the one of that group.
        let brought = Brought {
            proven: None,
            before: Some(before),
        };
        let invited = (invitation, Some(brought));
        join::accept(&place.hub, &place.net, invited, name, Vec::new()).await
    };
    change_place(house, true, come).await
}

/// What only this machine knew about the password. It is the same one there.
pub(crate) fn carry_over(before: &Hub, after: &Hub) -> Result<(), DaemonError> {
    let (known, key, changes, from, old, now) = before.with(|active| {
        let engine = &active.engine;
        Ok::<_, DaemonError>((
            proven(engine)?,
            password::key(engine)?,
            password::changes(engine)?,
            load::<Option<Label>>(engine, FROM)?,
            load::<Vec<(Label, Vec<u8>)>>(engine, BEFORE)?,
            shared(engine)?,
        ))
    })?;
    let is_unproven = guard::is_unproven(before)?;
    after.with(|active| {
        let engine = &active.engine;
        human::keep_password(engine, known.as_ref())?;
        password::set_key(engine, key)?;
        password::save_changes(engine, changes)?;
        save(engine, FROM, &from)?;
        save(engine, BEFORE, &old)?;
        // Until that of the others arrives, which is always newer than this one.
        match now {
            Some(now) => setting::save(engine, PASSWORD, &(0, now)),
            None => Ok(()),
        }
    })?;
    plane::carry_over(before, after)?;
    login::carry_over(before, after)?;
    page::carry_over(before, after)?;
    trust::carry_over(before, after)?;
    after.web.adopt(&before.web)?;
    if is_unproven {
        guard::mark_unproven(after)?;
    }
    Ok(())
}

/// The Human can type the password or change something while this machine is between both
/// groups, and that is noted in the one of before.
fn carry_late(before: &Hub, after: &Hub, began: u64) -> Result<(), DaemonError> {
    plane::carry_late(before, after)?;
    trust::carry_late(before, after)?;
    page::carry_late(before, after, began)?;
    let (known, key) = before.with(|active| {
        let engine = &active.engine;
        Ok::<_, DaemonError>((proven(engine)?, password::key(engine)?))
    })?;
    let Some(known) = known else {
        return Ok(());
    };
    after.with(|active| match proven(&active.engine)? {
        Some(_) => Ok(()),
        None => password::keep(&active.engine, &known, key),
    })
}

/// Enters another group in a new place, and then leaves the one of before. If it fails,
/// everything stays. `is_same` is whether both have the same password.
pub(super) async fn change_place<F: Future<Output = Result<(), DaemonError>>>(
    house: &Arc<House>,
    is_same: bool,
    enter: impl FnOnce(Arc<Room>) -> F,
) -> Result<(), DaemonError> {
    let began = now();
    house.login.load(house)?;
    let place = house.open_own(&folder::new(house)).await?;
    lock(&house.own.places).push(place.clone());
    let entered = enter(place.clone()).await;
    let old = {
        let mut places = lock(&house.own.places);
        let wanted = |one: &Arc<Room>| Arc::ptr_eq(one, &place) == entered.is_ok();
        let old = places.iter().find(|one| !wanted(one)).cloned();
        places.retain(wanted);
        old
    };
    if let Some(old) = old {
        if is_same && entered.is_ok() {
            carry_late(&old.hub, &place.hub, began)?;
            // The others may have sent their keys already.
            plane::settle(house)?;
            // What only the group is told was kept back until now.
            place.hub.changed();
        }
        // First, because murmur can end while the old one closes.
        house.login.save(house)?;
        house.close_own(&old).await?;
    }
    entered
}

/// Goes to a new group with the same password, and does something in between.
#[cfg(test)]
pub(crate) async fn move_during(
    house: &Arc<House>,
    action: impl Future<Output = Result<(), DaemonError>>,
) -> Result<(), DaemonError> {
    let _alone = house.own.alone.lock().await;
    let enter = async |place: Arc<Room>| {
        let enrolment = Enrolment {
            room: random()?,
            name: NAME.parse().map_err(|_| EngineError::Internal)?,
            founder: place.hub.key.id(),
            introducer: None,
            storage_key: random()?,
        };
        let machine = own_name(house).unwrap();
        join::enter(&place.hub, &place.net, &enrolment, || {
            place.hub.update(|engine| engine.found(machine, now()))?;
            carry_over(&house.own.group().unwrap(), &place.hub)
        })?;
        action.await
    };
    change_place(house, true, enter).await
}

/// Another machine in a room of this Human asks for a place in the group. Whoever took a
/// machine has what is needed here, which is what checks the password. They get nothing by
/// it that was not on the machine: the group opens no room.
pub(super) async fn take_in(
    house: &Arc<House>,
    hub: &Hub,
    peer: &Peer,
    proof: [u8; 32],
) -> Result<PeerOwnAnswer, DaemonError> {
    let place = house.own.place()?;
    let alike = Alike::new(&place.hub, hub, peer)?;
    let room = hub.room_id().ok_or(DaemonError::NoRoom)?;
    if !alike.is_right(peer.id, "", proof) || super::lost::was_removed(&place.hub, room, peer.id)? {
        return Err(OwnError::OtherPassword.into());
    }
    let PeerOwnAnswer::Come(code) = enter::come(&place).await? else {
        return Err(EngineError::Internal.into());
    };
    let proof = alike.proof(hub.key.id(), &code.0);
    Ok(PeerOwnAnswer::Taken { code, proof })
}
