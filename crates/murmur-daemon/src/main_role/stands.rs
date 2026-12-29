//! Who would serve the page, whether there is one or not. Whatever only one of the
//! Human's machines should do, and only those that they named, goes by this.

use murmur_core::{Label, MachineId};
use murmur_engine::{EngineError, MainChoice};

use super::{around::machines, holder};
use crate::{
    DaemonError, RoleError,
    house::House,
    hub::{Active, Hub, lock, now},
    plane, web,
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

/// Chooses who stands in, by name, for `Request::SetMainOrder`. Those that were not
/// named before may have the key of Plane from here, and those that are not any more
/// need a new yes for it.
pub(crate) fn set_order(house: &House, hub: &Hub, names: &[Label]) -> Result<(), DaemonError> {
    let home = web::home(house, hub)?;
    let main = lock(&house.main_role.picture).main;
    let page = holder(house).is_some();
    let (new, gone) = home.update(|engine| {
        let machines = engine.machines();
        let find = |name: &Label| {
            let found = machines.iter().find(|(_, known)| known == name);
            let (id, _) = found.ok_or_else(|| EngineError::UnknownMachine(name.clone()))?;
            match engine.is_same_human(*id) {
                true => Ok(*id),
                false => Err(DaemonError::from(RoleError::NotYours)),
            }
        };
        let order = names.iter().map(find).collect::<Result<Vec<_>, _>>()?;
        let known = engine
            .main_choice()
            .map_or(Vec::new(), |choice| choice.order);
        let new = order
            .iter()
            .zip(names)
            .filter(|(id, _)| !known.contains(id));
        let new: Vec<_> = new.map(|(_, name)| name.clone()).collect();
        let main_one = engine.main_choice().map(|choice| choice.main);
        let is_gone =
            |id: &MachineId| known.contains(id) && !order.contains(id) && main_one != Some(*id);
        let gone = machines.iter().filter(|(id, _)| is_gone(id));
        let gone: Vec<_> = gone.map(|(_, name)| name.clone()).collect();
        let choice = match engine.main_choice() {
            Some(before) => MainChoice { order, ..before },
            None => MainChoice {
                page,
                main: main.unwrap_or_else(|| engine.id()),
                order,
            },
        };
        engine.choose_main(choice, now())?;
        Ok::<_, DaemonError>((new, gone))
    })?;
    plane::named(hub, &new, &gone)
}
