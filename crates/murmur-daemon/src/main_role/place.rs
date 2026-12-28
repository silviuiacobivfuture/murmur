//! Who has a role now, for those who decide whether it moves.

use std::time::{Duration, Instant};

use murmur_core::{Label, MachineId};
use murmur_engine::EngineError;
use murmur_proto::{Holding, Role};

use super::{
    around::{Reach, reach},
    is_serving,
    picture::home,
};
use crate::{
    DaemonError, RoleError,
    house::House,
    hub::{Active, Hub, lock},
    takeover::Place,
};

/// Whether a machine of the session of `hub` serves the page now, as far as this
/// one can tell. It must say so itself, on a connection that is there, and be the
/// one that this machine knows to have the page. In a session that is not the
/// page's it has another key there, but still the same address.
pub(crate) fn serves_page(house: &House, hub: &Hub, machine: MachineId) -> bool {
    if machine == hub.key.id() {
        return is_serving(house);
    }
    let direct = reach(hub, machine, Duration::ZERO);
    if !matches!(&direct, Reach::Direct(Some(facts)) if facts.serving) {
        return false;
    }
    let (own, holder) = {
        let picture = lock(&house.main_role.picture);
        (picture.own, picture.holder)
    };
    if own == Some(hub.key.id()) {
        return holder == Some(machine);
    }
    let rooms = house.rooms();
    let page = rooms.iter().find(|room| Some(room.hub.key.id()) == own);
    let address = |hub: &Hub, id: MachineId| {
        let links = lock(&hub.links);
        links
            .get(&id)
            .map(|link| link.peer.connection.remote_address())
    };
    let known = page
        .zip(holder)
        .and_then(|(room, id)| address(&room.hub, id));
    known.is_some() && known == address(hub, machine)
}

/// Whether the page is on the main machine that the Human chose, and not on one that
/// stands in.
pub(crate) fn is_chosen_there(house: &House) -> bool {
    let picture = lock(&house.main_role.picture);
    let is_chosen = picture.shown.as_ref().is_some_and(|main| main.is_chosen);
    is_chosen && picture.main.is_some() && picture.main == picture.holder
}

/// Since when this machine runs without a longer break and knows how others are.
pub(crate) fn met_others(house: &House) -> Option<Instant> {
    lock(&house.main_role.picture).met
}

/// Who has a role in the session of `active`. `None` while nobody can say, for
/// example because the holder was lost only just now, or if there is no page.
pub(crate) fn place(house: &House, hub: &Hub, active: &Active, role: Role) -> Option<Place> {
    let picture = lock(&house.main_role.picture);
    let is_gone = |id| id != active.engine.id() && !reach(hub, id, Duration::ZERO).is_there();
    match role {
        Role::Main => {
            let (named, acting) = picture.main.zip(picture.holder)?;
            let state = picture.shown.as_ref()?.state;
            let chosen = active.engine.main_choice().map(|choice| choice.main);
            let chosen = chosen.filter(|id| active.engine.is_member(*id));
            // Otherwise it was looked at before the latest choice.
            if chosen.is_some_and(|chosen| chosen != named) {
                return None;
            }
            (picture.own == Some(active.engine.id())).then(|| Place {
                named,
                acting,
                // One that is there but cannot show the page is asked.
                is_away: state == Holding::Replaced && is_gone(named),
            })
        }
        Role::Home => {
            let (named, _) = home(active)?;
            let shown = picture.homes.get(&active.enrolment.session)?;
            let machines = active.engine.machines();
            let find = |name: &Label| machines.iter().find(|(_, known)| known == name);
            // Otherwise it was looked at before the latest choice.
            find(&shown.machine).filter(|(id, _)| *id == named)?;
            match (shown.state, &shown.standing_in) {
                (Holding::Here, _) => Some(Place {
                    named,
                    acting: named,
                    is_away: false,
                }),
                (Holding::Replaced, Some(other)) => Some(Place {
                    named,
                    acting: find(other)?.0,
                    is_away: is_gone(named),
                }),
                _ => None,
            }
        }
    }
}

/// Why nobody can be asked for a role now.
pub(crate) fn nobody(house: &House, hub: &Hub, role: Role) -> DaemonError {
    // Whoever has the session may be waiting for the picture.
    let session = hub.session_id();
    let picture = lock(&house.main_role.picture);
    let known = match role {
        // One that is there but was lost a moment ago has an address.
        Role::Main
            if picture.page_url.is_none()
                && picture
                    .shown
                    .as_ref()
                    .is_none_or(|main| main.state == Holding::Here) =>
        {
            return DaemonError::PageOff;
        }
        Role::Main => picture.shown.as_ref(),
        Role::Home => session.and_then(|id| picture.homes.get(&id)),
    };
    match known {
        Some(holder) => RoleError::HolderAway(holder.machine.clone()).into(),
        None => EngineError::Internal.into(),
    }
}
