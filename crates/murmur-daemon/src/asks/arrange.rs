//! The name of a room and of agents, and removed conversations.

use murmur_core::{Label, NameCheck, Named};
use murmur_engine::EngineError;
use murmur_proto::{ArrangeAsk, Refused, Reply};

use super::claudes;
use crate::{
    DaemonError, changes,
    clients::By,
    guide,
    house::House,
    hub::{Hub, now},
};

/// Checks a name for a room of this machine against those of its other rooms.
pub(crate) fn room_name(
    name: &Label,
    others: impl Iterator<Item = Label>,
) -> Result<Label, EngineError> {
    let others: Vec<_> = others.collect();
    let check = NameCheck::new(Named::Room).taken(&others);
    Ok(check.check(name.as_str())?)
}

/// Another name for the room of `hub`.
pub(crate) fn check_room_name(
    house: &House,
    hub: &Hub,
    name: &Label,
) -> Result<Label, EngineError> {
    let own = hub.room_id();
    let others = house.rooms().into_iter().filter_map(|room| room.hub.room());
    let others = others.filter(|(id, _)| Some(*id) != own);
    room_name(name, others.map(|(_, name)| name))
}

pub(super) async fn handle(
    house: &House,
    hub: &Hub,
    ask: ArrangeAsk,
    _by: &By,
) -> Result<Reply, DaemonError> {
    match ask {
        ArrangeAsk::RenameRoom { name } => {
            let name = check_room_name(house, hub, &name)?;
            hub.update(|engine| match engine.is_owners() {
                true => engine.rename_room(name, now()),
                false => Err(Refused::NotRoomOwner.into()),
            })?;
        }
        ArrangeAsk::RemoveConversation { with, undo } => {
            hub.update(|engine| engine.remove_conversation(&with, !undo, now()))?;
        }
        ArrangeAsk::RenameAgent { agent, name } => {
            hub.update(|engine| engine.rename_agent(&agent, name, now()))?;
        }
        ArrangeAsk::MoveAgent { agent, to } => changes::move_away(house, hub, &agent, &to)?,
        ArrangeAsk::SetGuide { hidden, skipped } => guide::set(hub, hidden, skipped)?,
        ArrangeAsk::FindClaudes => return claudes::find(house, hub).await,
    }
    Ok(Reply::Done)
}
