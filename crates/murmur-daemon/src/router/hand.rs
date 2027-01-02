//! Hands a message of the Human on. The router only names it: murmur looks it up in the
//! log of the group and copies it word for word. So neither the router nor an agent that
//! talked it into something can write in the name of the Human.

use std::{path::PathBuf, sync::Arc};

use murmur_core::{Address, MachineId, quote};
use murmur_engine::{Engine, EngineError};
use murmur_proto::{
    Activity, Attachment, EntryId, HandOn, Handed, HandedOn, MAX_ROUTER_NOTE, PeerAnswer,
    PeerAsked, PeerOwn, PeerOwnAnswer,
};
use tokio::task::block_in_place;

use super::{group, targets};
use crate::{
    DaemonError, RouteError, files,
    house::{House, Room, hex},
    hub::{Hub, now},
    human, own, start,
};

/// Refuses every other agent, and also one that was the router until now.
pub(super) fn require_router(engine: &mut Engine, claude_session: &str) -> Result<(), RouteError> {
    let me = engine.address(claude_session).ok();
    match me.is_some() && engine.is_router_on() && engine.lead() == me {
        true => Ok(()),
        false => Err(RouteError::NotRouter),
    }
}

pub(super) async fn by_router(
    house: &House,
    claude_session: &str,
    mut asked: HandOn,
) -> Result<Handed, DaemonError> {
    let group = group(house)?;
    let hub = &group.hub;
    asked.note = quote::line(&asked.note, usize::MAX).trim().to_owned();
    let end = asked.note.floor_char_boundary(MAX_ROUTER_NOTE);
    asked.note.truncate(end);
    if asked.note.is_empty() {
        return Err(RouteError::NoNote.into());
    }
    let _alone = hub.fleet.router.handing.lock().await;
    hub.with(|active| {
        let engine = &mut active.engine;
        require_router(engine, claude_session)?;
        if engine.said_to_router(asked.message).is_none() {
            return Err(RouteError::NoMessage.into());
        }
        // Once. Another place is for the Human to choose.
        match engine.handed(asked.message).last() {
            Some(handed) => Err(RouteError::Handed(handed.to.clone()).into()),
            None => Ok::<_, DaemonError>(()),
        }
    })?;
    let handed = bring_there(house, hub, asked).await?;
    note(house, hub, &handed)?;
    Ok(handed)
}

/// The Human chose another agent for it.
pub(super) async fn elsewhere(
    house: &House,
    message: EntryId,
    room: String,
    to: Address,
) -> Result<HandedOn, DaemonError> {
    let group = group(house)?;
    let hub = &group.hub;
    let _alone = hub.fleet.router.handing.lock().await;
    let before = hub.with(|active| match active.engine.said_to_router(message) {
        Some(_) => Ok(active.engine.handed(message).last().cloned()),
        None => Err(DaemonError::from(RouteError::NoMessage)),
    })?;
    if let Some(before) = &before
        && (&before.room, &before.to) == (&room, &to)
    {
        return Err(RouteError::Handed(to).into());
    }
    let asked = HandOn {
        message,
        room,
        to,
        note: String::new(),
        by_human: true,
    };
    // First the new one: if that fails, the message is still where it was.
    let handed = bring_there(house, hub, asked).await?;
    note(house, hub, &handed)?;
    let taken_back = match &before {
        Some(before) => take_back_there(house, hub, before).await,
        None => false,
    };
    Ok(HandedOn {
        handed,
        taken_back,
        kept_by: before.filter(|_| !taken_back).map(|before| before.to),
    })
}

fn note(house: &House, hub: &Hub, handed: &Handed) -> Result<(), DaemonError> {
    hub.update(|engine| engine.note_handed(handed.clone(), now()))?;
    house.tell_all(&Activity::HistoryChanged);
    Ok(())
}

fn room_here(house: &House, room: &str) -> Option<Arc<Room>> {
    let mut rooms = house.rooms().into_iter();
    rooms.find(|one| {
        let is_it = one.hub.room_id().is_some_and(|id| hex(&id) == room);
        is_it && !one.hub.is_removed()
    })
}

/// Here if this machine is in the room, and else on one that is.
async fn bring_there(house: &House, group: &Hub, asked: HandOn) -> Result<Handed, DaemonError> {
    if room_here(house, &asked.room).is_some() {
        return bring(house, asked).await;
    }
    let mut problem = DaemonError::from(RouteError::RoomAway);
    for machine in own::machines_in(group, &asked.room)? {
        match ask(group, machine, PeerOwn::HandOn(asked.clone())).await {
            Ok(PeerOwnAnswer::Handed(handed)) => return Ok(handed),
            Ok(_) => {}
            // It may have done it, so another machine must not do it again.
            Err(human::Unheard::Away) => return Err(RouteError::RoomAway.into()),
            Err(human::Unheard::Other(error)) => problem = error,
        }
    }
    Err(problem)
}

async fn ask(
    group: &Hub,
    machine: MachineId,
    asked: PeerOwn,
) -> Result<PeerOwnAnswer, human::Unheard> {
    match human::ask(group, machine, &PeerAsked::Own(asked), None).await? {
        PeerAnswer::Own(answer) => Ok(answer),
        _ => Err(human::Unheard::Other(
            murmur_net::NetError::Incompatible.into(),
        )),
    }
}

/// Copies a message into a room of this machine, also for another machine of the Human.
/// What it says comes from the log here, whoever asks.
pub(crate) async fn bring(house: &House, asked: HandOn) -> Result<Handed, DaemonError> {
    let group = group(house)?;
    let said = group
        .hub
        .with(|active| Ok::<_, DaemonError>(active.engine.said_to_router(asked.message)))?;
    let said = said.ok_or(RouteError::NoMessage)?;
    let room = room_here(house, &asked.room).ok_or(RouteError::RoomAway)?;
    // Only the Human's own agents that take messages are in there.
    let mut all = targets::here(house).into_iter();
    let is_it = |one: &murmur_proto::RouteTarget| one.room == asked.room && one.to == asked.to;
    let target = all.find(is_it);
    let target = target.ok_or_else(|| RouteError::NotThere(asked.to.clone()))?;
    let attachments = carry(&group.hub, &room.hub, &said.attachments).await?;
    let (words, note) = ((said.text, attachments), asked.note.as_str());
    let sent = room
        .hub
        .update(|engine| engine.hand_on(&asked.to, words, note, now()))?;
    room.hub.tell(Activity::HistoryChanged);
    Ok(Handed {
        message: asked.message,
        room: asked.room,
        room_name: target.room_name,
        to: sent.to,
        note: asked.note,
        entry: sent.id,
        by_human: asked.by_human,
    })
}

/// Each room has files of its own.
async fn carry(
    from: &Arc<Hub>,
    to: &Hub,
    attachments: &[Attachment],
) -> Result<Vec<Attachment>, DaemonError> {
    if attachments.is_empty() {
        return Ok(Vec::new());
    }
    for file in attachments {
        files::fetch(from, file).await?;
    }
    let folder = from
        .profile
        .path(&format!("hand-{}", start::letters::<8>()?));
    std::fs::create_dir_all(&folder)?;
    let carried = || {
        let mut all = Vec::with_capacity(attachments.len());
        for (index, file) in attachments.iter().enumerate() {
            // Two files can have the same name.
            let own: PathBuf = folder.join(index.to_string());
            std::fs::create_dir(&own)?;
            let path = files::save(from, file, &own, false)?;
            let mut stored = files::import(&*to.blobs()?, &[path])?;
            let mut stored = stored.pop().ok_or(EngineError::Internal)?;
            stored.name.clone_from(&file.name);
            all.push(stored);
        }
        Ok(all)
    };
    let carried = block_in_place(carried);
    std::fs::remove_dir_all(&folder)?;
    carried
}

async fn take_back_there(house: &House, group: &Hub, before: &Handed) -> bool {
    if room_here(house, &before.room).is_some() {
        return take_back(house, &before.room, before.entry).unwrap_or(false);
    }
    let machines = own::machines_in(group, &before.room).unwrap_or_default();
    let Some(machine) = machines.first() else {
        return false;
    };
    let (room, entry) = (before.room.clone(), before.entry);
    let answer = ask(group, *machine, PeerOwn::TakeBack { room, entry }).await;
    matches!(answer, Ok(PeerOwnAnswer::TakenBack(true)))
}

/// Whether its agent does not get it any more.
pub(crate) fn take_back(house: &House, room: &str, entry: EntryId) -> Result<bool, DaemonError> {
    let room = room_here(house, room).ok_or(RouteError::RoomAway)?;
    match room.hub.update(|engine| engine.take_back(&[entry], now())) {
        Ok(_) => {
            room.hub.tell(Activity::HistoryChanged);
            Ok(true)
        }
        Err(DaemonError::Engine(EngineError::Arrived)) => Ok(false),
        Err(error) => Err(error),
    }
}
