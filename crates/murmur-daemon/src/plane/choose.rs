//! The accounts that are here: which ones, what they are called, which room uses which,
//! and taking one away.

use std::collections::BTreeMap;

use murmur_core::Label;
use murmur_proto::{
    AccountId, AccountInfo, Change, Failure, PlaneAccount, PlaneId, PlaneKey, PlanePerson, Refused,
};

use super::{accounts, kept::Link, problem::PlaneProblem};
use crate::{DaemonError, changes, clients::By, house::House, hub::Hub};

/// All of them, for display. Never has a key.
pub(crate) fn list(house: &House, hub: &Hub) -> Vec<AccountInfo> {
    let now = hub.fleet.accounts.now();
    let mut rooms: BTreeMap<AccountId, Vec<Label>> = BTreeMap::new();
    let used = |hub: &Hub| match hub.with(|active| {
        let engine = &active.engine;
        // A room of somebody else has nothing of the Human's.
        let link = match engine.is_owners() {
            true => now.kept.of(engine),
            false => Link::Nothing,
        };
        Ok::<_, DaemonError>(link)
    }) {
        Ok(Link::Here(one, _)) => Some(one.id),
        _ => None,
    };
    for room in house.rooms() {
        if let (Some(id), Some((_, name))) = (used(&room.hub), room.hub.room()) {
            rooms.entry(id).or_default().push(name);
        }
    }
    let here = used(hub);
    let nobody = || PlanePerson {
        id: PlaneId(String::new()),
        name: String::new(),
    };
    let info = |(one, key): (&PlaneAccount, &PlaneKey)| AccountInfo {
        id: one.id.clone(),
        name: now.names.get(&one.id).unwrap_or(&one.name).clone(),
        address: key.address.clone(),
        workspace: key.workspace.clone(),
        account: key.account.clone().unwrap_or_else(nobody),
        rooms: rooms.get(&one.id).cloned().unwrap_or_default(),
        here: here.as_ref() == Some(&one.id),
        machines: now.holders.get(&one.id).cloned().unwrap_or_default(),
        problem: now
            .lost
            .get(&one.id)
            .map(|names| Failure::from(&PlaneProblem::Lost(names.clone()))),
    };
    let mut all: Vec<_> = now.kept.present().map(info).collect();
    all.sort_by(|a, b| a.name.cmp(&b.name));
    all
}

fn unknown(id: &AccountId) -> DaemonError {
    Refused::PlaneAccountUnknown(id.0.clone()).into()
}

pub(crate) fn rename(
    house: &House,
    (hub, by): (&Hub, &By),
    id: &AccountId,
    name: Label,
) -> Result<(), DaemonError> {
    hub.with(|active| changes::check_typed(&active.engine, by))?;
    accounts::change(house, |kept, stamp| {
        let is_other = |one: &PlaneAccount| one.id != *id && one.name == name;
        if kept.present().any(|(one, _)| is_other(one)) {
            return Err(Refused::PlaneNameTaken(name.to_string()).into());
        }
        let mut all = kept.accounts.iter_mut();
        let one = all.find(|one| one.id == *id && one.key.is_some());
        let one = one.ok_or_else(|| unknown(id))?;
        (one.name, one.named) = (name, stamp);
        Ok(())
    })
}

/// Chooses the account of this room. Its tasks are then those of that one.
pub(crate) fn use_here(hub: &Hub, by: &By, id: Option<&AccountId>) -> Result<(), DaemonError> {
    let now = hub.fleet.accounts.now();
    let change = match id {
        Some(id) => {
            let found = now.kept.find(id).and_then(|one| one.key.as_ref());
            let key = found.ok_or_else(|| unknown(id))?;
            Change::Plane {
                address: key.address.clone(),
                workspace: key.workspace.clone(),
                account: Some(id.clone()),
            }
        }
        None => Change::Plane {
            address: String::new(),
            workspace: String::new(),
            account: None,
        },
    };
    hub.update(|engine| {
        // Tasks of a room are its owner's.
        if !engine.is_owners() {
            return Err(DaemonError::from(Refused::NotRoomOwner));
        }
        changes::make_typed(engine, by, change)
    })?;
    hub.changed();
    hub.plane.look_now();
    Ok(())
}

/// Deletes a key on all of the Human's machines. Tasks stay in Plane.
pub(crate) fn disconnect(
    house: &House,
    hub: &Hub,
    by: &By,
    id: Option<AccountId>,
) -> Result<(), DaemonError> {
    let now = hub.fleet.accounts.now();
    let link = hub.with(|active| {
        changes::check_typed(&active.engine, by)?;
        Ok::<_, DaemonError>(now.kept.of(&active.engine))
    })?;
    let id = match (id, link) {
        (Some(id), _) => id,
        (None, Link::Here(one, _)) => one.id,
        // Its key is not here, and may never come. Then only this room gives it up.
        (None, Link::Away) => return use_here(hub, by, None),
        (None, Link::Nothing) => return Err(Refused::PlaneNotConnected.into()),
    };
    accounts::change(house, |kept, stamp| {
        let mut all = kept.accounts.iter_mut();
        let one = all.find(|one| one.id == id && one.key.is_some());
        let one = one.ok_or_else(|| unknown(&id))?;
        one.key = None;
        one.changed = stamp;
        one.holders.clear();
        Ok(())
    })?;
    hub.changed();
    Ok(())
}
