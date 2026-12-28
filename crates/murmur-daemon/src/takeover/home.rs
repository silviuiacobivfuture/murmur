//! The home of a session leaves this machine only with its own signature, as the
//! main machine does (`main_role/claim.rs`).

use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use murmur_core::MachineId;
use murmur_proto::EntryId;

use crate::{
    DaemonError,
    house::House,
    hub::{Active, Hub, lock, now},
    main_role::{Debt, Reach, home, met_others, reach, report},
    shared,
};

/// Kept in the session.
const DEBT: &str = "home_debt";

/// By this machine's key in each session.
pub(super) type Homes = HashMap<MachineId, Known>;

/// What the last look found.
#[derive(Clone, Copy)]
pub(super) struct Known {
    home: MachineId,
    since: Instant,
    chosen: Option<EntryId>,
    /// This machine is home for a while, and was there all the time since `met`.
    is_held: bool,
    met: Option<Instant>,
    contested: Option<Instant>,
}

/// Puts a choice right with which another machine took the home from this one.
pub(super) fn look(house: &House, hub: &Hub) -> Result<(), DaemonError> {
    let met = met_others(house);
    let own = hub.key.id();
    let before = lock(&house.takeover.0).homes.get(&own).copied();
    let found = hub.with(|active| {
        let home = home(active).map(|(home, _)| home);
        let debt = remember(hub, active, before, home)?;
        Ok::<_, DaemonError>((home, active.engine.home_chosen(), debt))
    })?;
    let (Some(home), chosen, debt) = found else {
        return Ok(());
    };
    let same = before.filter(|before| before.home == home);
    let since = same.map_or_else(Instant::now, |same| same.since);
    // Until then somebody else may have it, who had not heard of this.
    let long = |at: Instant| at.elapsed() >= house.timing.missing;
    let known = Known {
        home,
        since,
        chosen,
        is_held: home == own && met.is_some_and(long) && long(since),
        met,
        contested: before.and_then(|before| before.contested),
    };
    let taken_by = before
        .filter(|before| before.is_held && before.met == met && before.chosen != chosen)
        .and(chosen)
        .map(|chosen| chosen.author)
        .filter(|author| debt.is_theft(own, *author, home));
    if let Some(author) = taken_by {
        let recently = |at: Instant| at.elapsed() < house.timing.look;
        if known.contested.is_some_and(recently) {
            // What is known stays as it is, so it is looked at again.
            return Ok(());
        }
        let chosen = hub.update(|engine| {
            engine.choose_home(own, now())?;
            Ok::<_, DaemonError>(engine.home_chosen())
        })?;
        let known = Known {
            home: own,
            since: before.map_or(since, |before| before.since),
            chosen,
            is_held: true,
            contested: Some(Instant::now()),
            ..known
        };
        lock(&house.takeover.0).homes.insert(own, known);
        accept(hub, own);
        report(hub, author);
        return Ok(());
    }
    lock(&house.takeover.0).homes.insert(own, known);
    accept(hub, home);
    Ok(())
}

/// Tells the others whom this machine takes for the home. Not before it looked:
/// the log may name one that it does not put up with, and the new one would
/// think that it agrees. Then both would insist for ever.
fn accept(hub: &Hub, home: MachineId) {
    let before = lock(&hub.fleet.homes).insert(hub.key.id(), home);
    if before != Some(home) {
        hub.changed();
    }
}

/// Notes from whom this machine has the home, if it is new.
fn remember(
    hub: &Hub,
    active: &Active,
    before: Option<Known>,
    home: Option<MachineId>,
) -> Result<Debt, DaemonError> {
    let engine = &active.engine;
    let known = shared::load::<Debt>(engine, DEBT)?;
    let known = known.map(|(_, debt)| debt).unwrap_or_default();
    let mut debt = known.clone();
    debt.forgive(|former| {
        let reach = reach(hub, former, Duration::MAX);
        matches!(reach, Reach::Direct(Some(facts)) if facts.home.is_some() && facts.home == home)
    });
    let chosen = engine.home_chosen();
    let before = before.filter(|before| before.chosen != chosen);
    if let (Some(before), Some(chosen), Some(home)) = (before, chosen, home) {
        debt.note(engine.id(), before.home, chosen.author, home);
    }
    if debt != known {
        shared::save_here(engine, DEBT, &debt)?;
    }
    Ok(debt)
}
