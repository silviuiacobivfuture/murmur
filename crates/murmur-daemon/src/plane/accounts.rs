//! The accounts in Plane that the Human gave murmur, each with its key. Every machine
//! of the Human has all of them. They are kept encrypted in the group of own machines,
//! travel only on its connections, and are never in a log, since a log cannot forget.
//!
//! - `kept` says which change wins, and which account a room has.
//! - Which machines have had a key is kept with it. When one of them is removed, the
//!   Human learns that they need a new key: nobody can take a key back.
//! - Which account a room uses is in the log of that room, with the Human's yes.

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, Mutex},
};

use murmur_core::{Label, MachineId};
use murmur_engine::Engine;
use murmur_pair::PairError;
use murmur_proto::{AccountId, SharedAccounts};

use super::{budget, kept::Kept, old, problem::PlaneProblem};
use crate::{
    DaemonError,
    house::House,
    hub::{Hub, lock, now},
    shared::{self, MAX_AHEAD},
};

const KEPT: &str = "plane_accounts";
/// What is known now, for whoever holds the lock of a room: two locks at once could
/// wait for each other.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Now {
    pub(super) kept: Kept,
    /// No two are the same, also if two machines chose one name at the same time.
    pub(super) names: BTreeMap<AccountId, Label>,
    /// The own machines that have each key, and those that had it and are gone.
    pub(super) holders: BTreeMap<AccountId, Vec<String>>,
    pub(super) lost: BTreeMap<AccountId, Vec<String>>,
    /// All machines of the Human, this one among them. Each has a part of the requests.
    pub(super) machines: usize,
}

/// In `Fleet`.
#[derive(Default)]
pub(crate) struct State {
    now: Mutex<Arc<Now>>,
    /// What the others said last. Looked at again and again, since a clock that is wrong
    /// can be set.
    pub(super) heard: Mutex<BTreeMap<MachineId, SharedAccounts>>,
    /// With which account this machine reads tasks, by its key in the room.
    pub(super) reads: Mutex<BTreeMap<MachineId, AccountId>>,
    pub(super) budget: budget::State,
}

impl State {
    pub(super) fn now(&self) -> Arc<Now> {
        lock(&self.now).clone()
    }
}

/// It is JSON, since its parts have fields that can be left out.
pub(super) fn load(engine: &Engine) -> Result<Kept, DaemonError> {
    let Some((_, text)) = shared::load::<String>(engine, KEPT)? else {
        return Ok(Kept::default());
    };
    // The text itself must not get into the error.
    Ok(serde_json::from_str(&text).map_err(|_| PairError::Internal)?)
}

fn save(engine: &Engine, kept: &Kept) -> Result<(), DaemonError> {
    let text = serde_json::to_string(kept).map_err(|_| PairError::Internal)?;
    shared::save_here(engine, KEPT, &text)
}

/// The names as people see them. Of two with the same one, the one that was named later
/// gets a number, so what the Human knows already stays as it is.
fn names(kept: &Kept) -> BTreeMap<AccountId, Label> {
    let mut names: BTreeMap<AccountId, Label> = BTreeMap::new();
    let mut all: Vec<_> = kept.present().map(|(one, _)| one).collect();
    all.sort_by_key(|one| (one.named, &one.id));
    for one in all {
        let name = free(&one.name, |name| names.values().all(|known| known != name));
        names.insert(one.id.clone(), name);
    }
    names
}

/// The same name, or the first one with a number that is free.
pub(super) fn free(name: &Label, is_free: impl Fn(&Label) -> bool) -> Label {
    if is_free(name) {
        return name.clone();
    }
    let short: String = name.as_str().chars().take(50).collect();
    let short = short.trim_end_matches('-');
    let mut all = (2..1_000).filter_map(|number| format!("{short}-{number}").parse().ok());
    all.find(|name| is_free(name))
        .unwrap_or_else(|| name.clone())
}

fn picture(engine: &Engine, kept: Kept) -> Now {
    let split = |is_here: bool| {
        let all = kept.present().map(|(one, _)| {
            let holders = one.holders.iter();
            let wanted = holders.filter(|(id, _)| engine.is_member(*id) == is_here);
            let mut names = wanted.map(|(_, name)| name.clone()).collect::<Vec<_>>();
            names.sort();
            (one.id.clone(), names)
        });
        all.filter(|(_, names)| !names.is_empty()).collect()
    };
    Now {
        names: names(&kept),
        holders: split(true),
        lost: split(false),
        machines: engine.machines().len(),
        kept,
    }
}

/// The machines of a group that this one is about to be in.
fn coming(house: &House, group: &Arc<Hub>) -> BTreeSet<MachineId> {
    let places = house.own.places().into_iter();
    let next = places.filter(|place| !Arc::ptr_eq(&place.hub, group));
    let members = next.filter_map(|place| {
        let all = place
            .hub
            .with(|active| Ok::<_, DaemonError>(active.engine.machines()));
        all.ok()
    });
    members.flatten().map(|(id, _)| id).collect()
}

/// Brings together what this machine, the others and the rooms of before have. Called
/// after each change, and every half minute.
pub(crate) fn settle(house: &House) -> Result<(), DaemonError> {
    let first = house.first();
    let state = &first.hub.fleet.accounts;
    let Some(group) = house.own.group() else {
        return Ok(());
    };
    if group.is_removed() {
        // The others say that a new key is needed. This machine keeps none.
        group.with(|active| save(&active.engine, &Kept::default()))?;
        lock(&state.heard).clear();
        *lock(&state.now) = Arc::default();
        return Ok(());
    }
    let rooms = old::gather(house)?;
    let coming = coming(house, &group);
    let picture = group.with(|active| {
        let engine = &active.engine;
        let before = load(engine)?;
        let mut kept = before.clone();
        let mut heard = lock(&state.heard);
        // Nobody says it twice, so what comes from the next group waits for it.
        heard.retain(|id, _| engine.is_member(*id) || coming.contains(id));
        for (_, said) in heard.iter().filter(|(id, _)| engine.is_member(**id)) {
            kept.merge(said, now());
        }
        for room in &rooms {
            kept.merge(&room.as_shared(engine)?, now());
        }
        let machines = engine.machines().into_iter();
        let mut own = machines.filter(|(id, _)| *id == engine.id());
        if let Some((id, name)) = own.next() {
            kept.hold(id, &name);
        }
        if kept != before {
            save(engine, &kept)?;
        }
        Ok::<_, DaemonError>(picture(engine, kept))
    })?;
    // Only now: what is deleted there is kept here.
    for room in &rooms {
        room.clean(&picture.kept)?;
    }
    replace(house, &group, picture);
    budget::turn(house, &group);
    Ok(())
}

fn replace(house: &House, group: &Hub, new: Now) {
    let first = house.first();
    let state = &first.hub.fleet.accounts;
    let (old, new) = {
        let mut now = lock(&state.now);
        if **now == new {
            return;
        }
        let new = Arc::new(new);
        (std::mem::replace(&mut *now, new.clone()), new)
    };
    for (id, names) in &new.lost {
        if old.lost.get(id) != Some(names) {
            let problem = PlaneProblem::Lost(names.clone());
            first.hub.problem(&DaemonError::PlaneSetup(problem));
        }
    }
    for room in house.rooms() {
        room.hub.changed();
        room.hub.plane.poke.notify_one();
    }
    group.changed();
}

/// Changes what the Human chose here, so that it wins on every machine.
pub(super) fn change<T>(
    house: &House,
    action: impl FnOnce(&mut Kept, u64) -> Result<T, DaemonError>,
) -> Result<T, DaemonError> {
    let group = house.own.group().ok_or(crate::OwnError::NoPassword)?;
    let is_sure = shared::is_clock_sure(&group)?;
    let done = group.with(|active| {
        let engine = &active.engine;
        let mut kept = load(engine)?;
        let stamps = kept
            .accounts
            .iter()
            .flat_map(|one| [one.changed, one.named]);
        let latest = stamps.max().unwrap_or(0);
        let stamp = match latest <= now().saturating_add(MAX_AHEAD) {
            true => now().max(latest.saturating_add(1)),
            false if is_sure => now(),
            false => return Err(DaemonError::Clock(None)),
        };
        let done = action(&mut kept, stamp)?;
        save(engine, &kept)?;
        Ok(done)
    })?;
    // This machine may have come into another group just now.
    if let Some(new) = house.own.group().filter(|new| !Arc::ptr_eq(new, &group)) {
        carry_late(&group, &new)?;
    }
    settle(house)?;
    Ok(done)
}

/// How many accounts this machine knows.
pub(crate) fn accounts_here(house: &House) -> u32 {
    house.first().hub.fleet.accounts.now().names.len() as u32
}

/// Whether no other machine has the key of some account.
pub(crate) fn only_on(house: &House, machine: &Label) -> bool {
    let now = house.first().hub.fleet.accounts.now();
    let is_only = |names: &Vec<String>| names.iter().all(|name| name == machine.as_str());
    now.holders.values().any(is_only)
}

/// In a group that goes on from a backup, each machine has another ID.
pub(crate) fn forget_holders(engine: &Engine) -> Result<(), DaemonError> {
    let mut kept = load(engine)?;
    if kept.accounts.is_empty() {
        return Ok(());
    }
    for one in &mut kept.accounts {
        one.holders.clear();
    }
    save(engine, &kept)
}

/// What the Human chose while this machine was between both groups.
pub(crate) fn carry_late(before: &Hub, after: &Hub) -> Result<(), DaemonError> {
    let late = before.with(|active| load(&active.engine))?;
    let mut late = SharedAccounts {
        accounts: late.accounts,
        off: late.off,
        ..SharedAccounts::default()
    };
    for one in &mut late.accounts {
        one.holders.clear();
    }
    after.with(|active| {
        let known = load(&active.engine)?;
        let mut kept = known.clone();
        kept.merge(&late, now());
        match kept == known {
            true => Ok(()),
            false => save(&active.engine, &kept),
        }
    })
}

/// What a machine takes along when its group becomes one with another.
pub(crate) fn carry_over(before: &Hub, after: &Hub) -> Result<(), DaemonError> {
    let mut kept = before.with(|active| load(&active.engine))?;
    // It has another ID there, and says so itself.
    for one in &mut kept.accounts {
        one.holders.clear();
    }
    after.with(|active| save(&active.engine, &kept))
}
