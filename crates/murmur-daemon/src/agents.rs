//! Lets a Claude instance take part in a session.

use std::{path::Path, sync::Arc};

use murmur_core::{Address, Label};
use murmur_engine::Engine;

use crate::{
    DaemonError,
    house::{House, Room},
    hub::now,
};

pub(crate) fn enable(
    house: &House,
    room: &Arc<Room>,
    claude_session: &str,
    name: Option<Label>,
    title: Option<String>,
    folder: &Path,
) -> Result<Address, DaemonError> {
    let hub = &room.hub;
    let before = house.room_with(claude_session);
    let address = hub.update(|engine| {
        engine.enable_agent(claude_session, name, title.as_deref(), folder, now())
    })?;
    // The Human moved it here. It can be in one session only.
    if let Some(before) = before.filter(|before| !Arc::ptr_eq(&before.hub, hub)) {
        let gone = |engine: &mut Engine| engine.disable_agent(claude_session, now());
        before.hub.update(gone)?;
    }
    Ok(address)
}
