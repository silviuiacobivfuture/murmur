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

pub fn old_main(seed: u8, page: bool) -> Event {
    Event::Main {
        page,
        main: id(seed),
        order: Vec::new(),
    }
}

/// What must be the same on all machines of a Human. When something arrived is
/// not.
pub fn view(engine: &Engine) -> String {
    format!(
        "{:?} {:?} {:?} {:?}",
        engine.old_page(),
        engine.asked_for_role(0),
        engine.last_lead(),
        engine.waits_since().is_some()
    )
}
