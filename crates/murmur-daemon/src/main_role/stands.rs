//! Who would serve the page, whether there is one or not. Whatever only one of the
//! Human's machines should do, and only those that they named, goes by this.

use murmur_core::MachineId;

use super::around::machines;
use crate::{
    DaemonError,
    house::House,
    hub::{Active, Hub, lock},
    web,
};

/// The main machine and those that the Human named to stand in for it, in order, by
/// their keys in this room. If none of them is in the room, it is the one that
/// began it, or else the first by its key. Empty until this machine knows.
pub(crate) fn keepers(house: &House, hub: &Hub) -> Vec<MachineId> {
    let main = {
        let picture = lock(&house.main_role.picture);
        if picture.own.is_none() {
            return Vec::new();
        }
        picture.main
    };
    let page = web::room(house);
    let named = page.hub.with(|active| {
        let names = machines(active);
        let choice = active.engine.main_choice();
        let chosen = choice.as_ref().map(|choice| choice.main);
        let chosen = chosen.filter(|id| names.contains_key(id));
        let order = choice.into_iter().flat_map(|choice| choice.order);
        let all = chosen.or(main).into_iter().chain(order);
        let named = all.filter_map(|id| Some((id, names.get(&id)?.clone())));
        Ok::<_, DaemonError>(named.collect::<Vec<_>>())
    });
    let found = hub.with(|active| {
        let here = machines(active);
        // A machine has another key in each room, so its name has to do.
        let is_page = std::ptr::eq(&*page.hub, hub);
        let named = named?.into_iter().filter_map(|(id, name)| match is_page {
            true => Some(id),
            false => here
                .iter()
                .find(|(_, one)| **one == name)
                .map(|(id, _)| *id),
        });
        let mut found: Vec<_> = named.collect();
        let mut seen = std::collections::BTreeSet::new();
        found.retain(|id| seen.insert(*id));
        if found.is_empty() {
            found.extend(usual(active));
        }
        Ok::<_, DaemonError>(found)
    });
    found.unwrap_or_default()
}

fn usual(active: &Active) -> Option<MachineId> {
    let here = machines(active);
    let founder = active.enrolment.founder;
    match here.contains_key(&founder) {
        true => Some(founder),
        false => here.keys().next().copied(),
    }
}
