//! New rooms, and rooms that an invitation leads to, for clients of this machine and for
//! `control`.

use std::sync::Arc;

use murmur_core::Label;
use murmur_proto::Invitation;

use crate::{
    DaemonError, asks,
    defaults::Protection,
    house::{House, Room},
    join, main_role,
};

pub(crate) async fn create(
    house: &House,
    name: Label,
    machine: Label,
    another: bool,
    protection: Protection,
) -> Result<Arc<Room>, DaemonError> {
    let create = async |room: Arc<Room>, known: Vec<(_, Label)>| {
        let name = asks::room_name(&name, known.into_iter().map(|(_, known)| known))?;
        join::create(&room.hub, &room.net, name, machine, protection).await
    };
    let entered = house.enter(another, create).await?;
    // The room is there. If the page cannot start, the Human is told.
    let _ = main_role::begin(house, &entered.hub).await;
    Ok(entered)
}

/// With what checks the password of the room, if a machine of this Human brings this one.
pub(crate) async fn accept(
    house: &House,
    invitation: (Invitation, Option<Vec<u8>>),
    machine: Label,
    another: bool,
) -> Result<Arc<Room>, DaemonError> {
    let accept = async |room: Arc<Room>, known: Vec<([u8; 16], _)>| {
        let known = known.into_iter().map(|(id, _)| id).collect();
        join::accept(&room.hub, &room.net, invitation, machine, known).await
    };
    house.enter(another, accept).await
}
