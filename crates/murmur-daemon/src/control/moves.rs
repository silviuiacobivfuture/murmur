//! Agents of this machine that go to one of its rooms, because the Human said so on
//! another machine. Only a Claude that this machine finds itself can come, with the
//! folder where it really is: agents may later be started in those folders.

use std::sync::Arc;

use murmur_core::Label;
use murmur_proto::Reply;

use super::there::agrees;
use crate::{
    ControlError, DaemonError, agents, asks,
    house::{House, Room},
};

pub(super) async fn enable(
    house: &House,
    (shared, room): (&Arc<Room>, &Arc<Room>),
    session: &str,
    name: Option<Label>,
) -> Result<Reply, DaemonError> {
    let Reply::Claudes { claudes, .. } = asks::find_claudes(house, &room.hub).await? else {
        return Err(ControlError::NoClaude.into());
    };
    let mut claudes = claudes.into_iter();
    let found = claudes.find(|claude| claude.claude_session == session);
    let found = found.ok_or(ControlError::NoClaude)?;
    // It leaves a room that has a say in it too.
    if let Some(before) = house.room_with(session) {
        agrees(shared, &before)?;
    }
    let joining = agents::Joining {
        claude_session: session,
        name: name.clone(),
        title: Some(found.title).filter(|title| !title.is_empty()),
        folder: found.folder.as_ref(),
    };
    match (name, found.agent) {
        (None, Some(agent)) => agents::enable_as(house, room, agent.name, joining),
        _ => agents::enable(house, room, joining),
    }
}
