//! Lets a Claude instance take part in a room.

use std::{path::Path, sync::Arc};

use murmur_core::Label;
use murmur_engine::{Engine, EngineError};
use murmur_proto::Reply;

use crate::{
    DaemonError, changes,
    clients::By,
    house::{House, Room},
    hub::now,
};

/// A Claude that wants to be in a room.
#[derive(Clone)]
pub(crate) struct Joining<'a> {
    pub(crate) claude_session: &'a str,
    pub(crate) name: Option<Label>,
    pub(crate) title: Option<String>,
    pub(crate) folder: &'a Path,
}

fn room_before(house: &House, room: &Arc<Room>, claude_session: &str) -> Option<Arc<Room>> {
    let before = house.room_with(claude_session);
    before.filter(|before| !Arc::ptr_eq(before, room))
}

pub(crate) fn join(
    house: &House,
    room: &Arc<Room>,
    by: &By,
    joining: Joining<'_>,
) -> Result<Reply, DaemonError> {
    match room_before(house, room, joining.claude_session) {
        Some(before) => changes::move_here(house, (&before, room), by, joining),
        None => enable(house, room, joining),
    }
}

/// Like [`enable`], under the name that it has already, unless another one is called
/// like it there.
pub(crate) fn enable_as(
    house: &House,
    room: &Arc<Room>,
    name: Label,
    joining: Joining<'_>,
) -> Result<Reply, DaemonError> {
    let named = Joining {
        name: Some(name),
        ..joining.clone()
    };
    match enable(house, room, named) {
        Err(DaemonError::Engine(EngineError::Name(_))) => enable(house, room, joining),
        done => done,
    }
}

/// Puts it into `room`, and takes it out of the one that it is in. For whoever made
/// sure that it may move.
pub(crate) fn enable(
    house: &House,
    room: &Arc<Room>,
    joining: Joining<'_>,
) -> Result<Reply, DaemonError> {
    let Joining {
        claude_session,
        name,
        title,
        folder,
    } = joining;
    let before = room_before(house, room, claude_session);
    // Before it is anywhere else, or it would be in both rooms.
    if let Some(before) = &before {
        before.hub.with(|active| {
            let address = active.engine.address(claude_session)?;
            active.engine.require_not_lead(&address)
        })?;
    }
    let address = room.hub.update(|engine| {
        engine.enable_agent(claude_session, name, title.as_deref(), folder, now())
    })?;
    // It can be in one room only.
    if let Some(before) = before {
        let gone = |engine: &mut Engine| engine.disable_agent(claude_session, now());
        before.hub.update(gone)?;
    }
    Ok(Reply::Enabled { address })
}
