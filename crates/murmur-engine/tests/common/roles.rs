//! What entries about roles look like, and what they lead to.

use murmur_core::MachineId;
use murmur_engine::Engine;
use murmur_proto::{EntryId, Event, RoleEnd};

use super::key;

pub fn id(seed: u8) -> MachineId {
    key(seed).id()
}

pub fn answer(request: EntryId, allow: bool, page: bool) -> Event {
    Event::RoleAnswered {
        request,
        allow,
        page,
    }
}

pub fn close(request: EntryId, how: RoleEnd) -> Event {
    Event::RoleClosed { request, how }
}

/// What must be the same on all machines of a Human. When something arrived is
/// not.
pub fn view(engine: &Engine) -> String {
    let mut asked = engine.roles_asked();
    asked.iter_mut().for_each(|asked| asked.since = 0);
    format!(
        "{:?} {:?} {asked:?} {:?} {:?}",
        engine.main_choice(),
        engine.lead_place(),
        engine.last_lead(),
        engine.waits_since().is_some()
    )
}
