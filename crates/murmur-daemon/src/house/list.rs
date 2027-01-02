//! The rooms by name, and as a list for screens.

use std::sync::Arc;

use murmur_proto::RoomInfo;

use super::{House, Room, hex};
use crate::{
    DaemonError, guard,
    hub::{Hub, lock},
    inbox, members, web,
};

impl House {
    /// Finds a room by its name, or by the beginning of its ID.
    pub(crate) fn find(&self, typed: &str) -> Result<Arc<Room>, DaemonError> {
        let all: Vec<_> = self
            .rooms()
            .into_iter()
            .filter_map(|room| Some((room.hub.room()?, room)))
            .collect();
        let named = all.iter().filter(|((_, name), _)| name.as_str() == typed);
        let mut found: Vec<_> = named.collect();
        if found.is_empty() && typed.len() >= 4 {
            let typed = typed.to_lowercase();
            let by_id = all
                .iter()
                .filter(|((id, _), _)| hex(id).starts_with(&typed));
            found = by_id.collect();
        }
        match found.as_slice() {
            [] => Err(DaemonError::UnknownRoom(typed.into())),
            [(_, room)] => Ok(room.clone()),
            _ => Err(DaemonError::AmbiguousRoom(typed.into())),
        }
    }

    /// Every room, for display. `current` is the one that is being shown.
    pub(crate) fn room_infos(&self, current: &Hub) -> Vec<RoomInfo> {
        let page = web::room(self);
        let info = |room: Arc<Room>| {
            let hub = &room.hub;
            let links = lock(&hub.links).len();
            let info = hub.with(|active| {
                let engine = &active.engine;
                let agents = engine.agents().into_iter().map(|agent| agent.name);
                let is_own = !engine.is_foreign_room();
                let is_shown = std::ptr::eq(Arc::as_ptr(hub), current);
                Ok::<_, DaemonError>(RoomInfo {
                    id: hex(&active.enrolment.room),
                    name: active.room_name(),
                    owner: engine.human_name(None),
                    is_own,
                    is_shown,
                    has_page: Arc::ptr_eq(hub, &page.hub),
                    has_plane: engine.allowed_plane().is_some(),
                    machines: engine.machines().len(),
                    online: links + 1,
                    waiting: inbox::waiting(self, hub, active),
                    agents: agents.collect(),
                    pin_set: Some(guard::stored_pin(engine)?.1.is_some()),
                    is_ready: is_own.then(|| engine.lacks().is_empty()),
                    brief: Some(engine.brief()),
                    members: members::all(hub, engine, is_shown),
                })
            });
            info.ok()
        };
        self.rooms().into_iter().filter_map(info).collect()
    }
}
