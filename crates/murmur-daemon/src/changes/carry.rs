//! Does on this machine what the Human allowed on any of theirs.

use std::sync::{Arc, atomic::Ordering};

use murmur_core::Label;
use murmur_engine::EngineError;
use murmur_proto::{Change, GuestAct, GuestWish, HumanId};

use super::typed;
use crate::{
    DaemonError, agents, drive,
    house::{House, Room},
    hub::{Active, Hub, now},
    human, work,
};

/// Does what the Human allowed on whichever machine, and what is for this one.
pub(crate) async fn run(house: Arc<House>) {
    let mut changes = house.first().hub.fleet.changes.subscribe();
    loop {
        changes.borrow_and_update();
        for room in house.rooms() {
            carry_out(&house, &room).await;
            work::title::name_closed(&room.hub);
        }
        if changes.changed().await.is_err() {
            return;
        }
    }
}

async fn carry_out(house: &Arc<House>, room: &Arc<Room>) {
    let hub = &room.hub;
    let is_due = |active: &mut Active| {
        let due = active.engine.granted(now())?;
        // Before it is done: it must not happen again after a crash, when things
        // can be different.
        for (id, _) in &due {
            active.engine.note_carried(*id)?;
        }
        Ok::<_, EngineError>(due)
    };
    if !hub.is_in_room() {
        return;
    }
    let due = match hub.with(is_due) {
        Ok(due) => due,
        Err(error) => return hub.problem(&error),
    };
    for (_, change) in due {
        let done = match change {
            Change::MoveAgent { agent, room: to } => move_away(house, hub, &agent.agent, &to),
            Change::Leave { .. } => {
                // Nothing else can be done here after that.
                match leave(hub).await {
                    Ok(()) => return close(house, room).await,
                    Err(error) => Err(error),
                }
            }
            Change::ForGuest {
                agent,
                who,
                wish,
                claude,
                ..
            } => grant_guest(house, hub, (&agent.agent, &claude), who, wish),
            Change::StartModel { tune } => drive::set_start_tune(hub, tune),
            typed @ Change::Typed { .. } => typed::run(house, room, &typed).await,
            _ => Ok(()),
        };
        if let Err(error) = done {
            hub.problem(&error);
        }
    }
}

fn grant_guest(
    house: &House,
    hub: &Hub,
    agent: (&Label, &str),
    who: Option<HumanId>,
    wish: GuestWish,
) -> Result<(), DaemonError> {
    if hub.update(|engine| engine.grant_guest(agent, who, wish, now()))? {
        human::start_again(house, hub, agent.0)?;
        let act = GuestAct::Start {
            agent: agent.0.clone(),
            unasked: true,
        };
        hub.update(|engine| engine.note_guest(who, &act, None, now()))?;
    }
    Ok(())
}

/// Takes an agent of `hub` to another room of this machine.
pub(crate) fn move_away(
    house: &House,
    hub: &Hub,
    agent: &Label,
    to: &str,
) -> Result<(), DaemonError> {
    let target = house.find(to)?;
    let (session, info) = hub.with(|active| {
        let engine = &mut active.engine;
        let session = engine.session_named(agent).ok_or(EngineError::NotEnabled)?;
        let address = engine.address(&session)?;
        engine.require_not_lead(&address)?;
        let mut known = engine.agents().into_iter();
        let info = known.find(|info| info.name == *agent);
        Ok::<_, DaemonError>((session, info.ok_or(EngineError::NotEnabled)?))
    })?;
    let joining = agents::Joining {
        claude_session: &session,
        name: None,
        title: Some(info.title.clone()),
        folder: info.folder.as_ref(),
    };
    agents::enable_as(house, &target, agent.clone(), joining).map(|_| ())
}

/// Tells the others, and makes sure that everything of the room is deleted even
/// after a crash.
pub(crate) async fn leave(hub: &Hub) -> Result<(), DaemonError> {
    if !hub.is_in_room() {
        return Err(DaemonError::NoRoom);
    }
    // Leaving must work even for a machine that was already removed.
    let _ = hub.with(|active| active.engine.leave(now()));
    hub.changed();
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    // Only what is on the disk by now can be promised.
    tokio::task::block_in_place(|| hub.profile.begin_erasing())?;
    Ok(())
}

async fn close(house: &House, room: &Arc<Room>) {
    room.hub.is_leaving.store(true, Ordering::Relaxed);
    if let Err(error) = house.close_room(room).await {
        house.first().hub.problem(&error);
    }
}
