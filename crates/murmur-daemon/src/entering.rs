//! New rooms, and rooms that an invitation leads to, for clients of this machine and for
//! `control`.

use std::sync::Arc;

use murmur_core::Label;
use murmur_proto::{Invitation, Secret};

use crate::{
    DaemonError, asks,
    defaults::Protection,
    house::{House, Room},
    join, main_role, own, start,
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
    start::wants_first(&entered.hub);
    // The room is there. If the page cannot start, the Human is told.
    let _ = main_role::begin(house, &entered.hub).await;
    own::entered(house).await?;
    Ok(entered)
}

/// With what it takes along, if it goes into a room of this Human.
pub(crate) async fn accept(
    house: &House,
    invitation: (Invitation, Option<join::Brought>),
    machine: Label,
    another: bool,
) -> Result<Arc<Room>, DaemonError> {
    let accept = async |room: Arc<Room>, known: Vec<([u8; 16], _)>| {
        let known = known.into_iter().map(|(id, _)| id).collect();
        join::accept(&room.hub, &room.net, invitation, machine, known).await
    };
    let entered = house.enter(another, accept).await?;
    own::entered(house).await?;
    Ok(entered)
}

/// Joins a room of the same Human.
pub(crate) async fn join(
    house: &House,
    to: join::Destination,
    machine: Label,
    password: Secret,
    another: bool,
) -> Result<Arc<Room>, DaemonError> {
    let join = async |room: Arc<Room>, known: Vec<([u8; 16], _)>| {
        let known = known.into_iter().map(|(id, _)| id).collect();
        join::join(&room.hub, &room.net, to, machine, password, known).await
    };
    let entered = house.enter(another, join).await?;
    own::entered(house).await?;
    Ok(entered)
}
