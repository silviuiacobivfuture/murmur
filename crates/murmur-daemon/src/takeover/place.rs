//! Where new leads start leaves this machine only with its own signature, as the
//! main machine does (`main_role/claim.rs`).

use std::{collections::HashMap, time::Instant};

use murmur_core::MachineId;
use murmur_proto::EntryId;

use crate::{
    DaemonError,
    house::House,
    hub::{Active, Hub, lock, now},
    main_role::{Debt, Reach, lead_place, met_others, reach, report},
    shared,
};

/// Kept in the room.
const DEBT: &str = "home_debt";

/// By this machine's key in each room.
pub(super) type Places = HashMap<MachineId, Known>;

/// What the last look found.
#[derive(Clone, Copy)]
pub(super) struct Known {
    place: MachineId,
    since: Instant,
    chosen: Option<EntryId>,
    /// Whether new leads start here for a while already. This machine was there all
    /// the time since `met`.
    is_held: bool,
    met: Option<Instant>,
    contested: Option<Instant>,
}

/// Puts a choice right with which another machine took the role from this one.
pub(super) fn look(house: &House, hub: &Hub) -> Result<(), DaemonError> {
    let met = met_others(house);
    let own = hub.key.id();
    let before = lock(&house.takeover.0).places.get(&own).copied();
    let found = hub.with(|active| {
        let place = lead_place(active).map(|(place, _)| place);
        let debt = remember(hub, active, before, place)?;
        Ok::<_, DaemonError>((place, active.engine.lead_placed(), debt))
    })?;
    let (Some(place), chosen, debt) = found else {
        return Ok(());
    };
    let same = before.filter(|before| before.place == place);
    let since = same.map_or_else(Instant::now, |same| same.since);
    // Until then somebody else may have it, who had not heard of this.
    let long = |at: Instant| at.elapsed() >= house.timing.missing;
    let known = Known {
        place,
        since,
        chosen,
        is_held: place == own && met.is_some_and(long) && long(since),
        met,
        contested: before.and_then(|before| before.contested),
    };
    let taken_by = before
        .filter(|before| before.is_held && before.met == met && before.chosen != chosen)
        .and(chosen)
        .map(|chosen| chosen.author)
        .filter(|author| debt.is_theft(own, *author, place));
    if let Some(author) = taken_by {
        let recently = |at: Instant| at.elapsed() < house.timing.look;
        if known.contested.is_some_and(recently) {
            // What is known stays as it is, so it is looked at again.
            return Ok(());
        }
        let chosen = hub.update(|engine| {
            engine.place_lead(own, now())?;
            Ok::<_, DaemonError>(engine.lead_placed())
        })?;
        let known = Known {
            place: own,
            since: before.map_or(since, |before| before.since),
            chosen,
            is_held: true,
            contested: Some(Instant::now()),
            ..known
        };
        lock(&house.takeover.0).places.insert(own, known);
        accept(hub, own);
        report(hub, author);
        return Ok(());
    }
    lock(&house.takeover.0).places.insert(own, known);
    accept(hub, place);
    Ok(())
}

/// Tells the others where new leads start, as far as this machine knows. Not before it looked:
/// the log may name one that it does not put up with, and the new one would
/// think that it agrees. Then both would insist for ever.
fn accept(hub: &Hub, place: MachineId) {
    let before = lock(&hub.fleet.places).insert(hub.key.id(), place);
    if before != Some(place) {
        hub.changed();
    }
}

/// Notes who chose this machine for new leads, if that is new.
fn remember(
    hub: &Hub,
    active: &Active,
    before: Option<Known>,
    place: Option<MachineId>,
) -> Result<Debt, DaemonError> {
    let engine = &active.engine;
    let known = shared::load::<Debt>(engine, DEBT)?;
    let known = known.map(|(_, debt)| debt).unwrap_or_default();
    let mut debt = known.clone();
    debt.forgive(|former| {
        let reach = reach(hub, former);
        matches!(reach, Reach::Direct(Some(facts)) if facts.lead_on.is_some() && facts.lead_on == place)
    });
    let chosen = engine.lead_placed();
    let before = before.filter(|before| before.chosen != chosen);
    if let (Some(before), Some(chosen), Some(place)) = (before, chosen, place) {
        debt.note(engine.id(), before.place, chosen.author, place);
    }
    if debt != known {
        shared::save_here(engine, DEBT, &debt)?;
    }
    Ok(debt)
}
