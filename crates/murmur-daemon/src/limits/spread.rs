//! Looks at limits and at rules with an end, whenever something changed and every now and
//! then. Limits for all rooms are in the log of each, so that machines which share only one
//! room agree as well. This machine also keeps them itself, for the next room.

use std::{sync::Arc, time::Duration};

use murmur_proto::{Author, Change, LimitOf, WorkLimits};
use tokio::{task::block_in_place, time::sleep};

use super::{hold, meter};
use crate::{
    DaemonError,
    house::House,
    hub::{Hub, now},
    profile::LIMITS,
};

/// With when it was set.
type Kept = Option<(WorkLimits, u64)>;

pub(crate) async fn run(house: Arc<House>) {
    let mut changes = house.first().hub.fleet.changes.subscribe();
    let mut last = now();
    loop {
        changes.borrow_and_update();
        let time = now();
        let next = block_in_place(|| look(&house, last));
        last = time;
        tokio::select! {
            changed = changes.changed() => if changed.is_err() { return },
            () = sleep(next) => {}
        }
    }
}

/// `last` is when it looked before. Returns after how long something happens by itself.
fn look(house: &House, last: u64) -> Duration {
    let mut rooms = house.rooms();
    rooms.retain(|room| room.hub.is_in_room() && !room.hub.is_removed());
    let places: Vec<_> = rooms.iter().map(|room| hold::place_of(&room.hub)).collect();
    hold::forget_rooms(&house.first().hub, &places);
    let mut next = house.timing.look;
    for room in &rooms {
        match look_at(&room.hub, last) {
            Ok(end) => next = next.min(end),
            Err(error) => room.hub.problem(&error),
        }
    }
    if let Err(error) = spread(house) {
        house.first().hub.problem(&error);
    }
    next
}

fn look_at(hub: &Hub, last: u64) -> Result<Duration, DaemonError> {
    let (is_due, end, is_new) = hub.with(|active| {
        hold::note(hub, active);
        let engine = &active.engine;
        let due = engine.has_due_rules(now());
        let end = engine.next_end(now());
        let is_soon = engine.has_rules_soon(last, now());
        let is_new = meter::measure(hub, active)?;
        Ok::<_, DaemonError>((due, end, is_new || is_soon))
    })?;
    // Only then, since an update wakes every task, also this one.
    if is_due {
        hub.update(|engine| engine.end_rules(now()))?;
    } else if is_new {
        hub.changed();
    }
    let left = end.map(|end| Duration::from_millis(end.saturating_sub(now()).max(1)));
    Ok(left.unwrap_or(Duration::MAX))
}

fn spread(house: &House) -> Result<(), DaemonError> {
    let profile = house.profile()?;
    // One that a newer version wrote is as good as none, since the rooms have it too.
    let kept: Kept = profile.load(LIMITS).ok().flatten();
    let mut rooms = house.rooms();
    rooms.retain(|room| room.hub.is_in_room() && !room.hub.is_removed());
    let known = |hub: &Hub| {
        let known = hub.with(|active| Ok::<_, DaemonError>(active.engine.limits_of_all()));
        known.ok().flatten()
    };
    let found = rooms.iter().filter_map(|room| known(&room.hub));
    let Some((limits, at)) = found.chain(kept).max_by_key(|(_, at)| *at) else {
        return Ok(());
    };
    for room in &rooms {
        let held = known(&room.hub);
        if held.is_some_and(|(_, held)| held >= at) || (held.is_none() && limits.is_empty()) {
            continue;
        }
        let of = LimitOf::All;
        let change = Change::Limit { of, limits, at };
        room.hub
            .update(|engine| engine.make_change(Author::Human, change, now()))?;
    }
    match kept == Some((limits, at)) {
        true => Ok(()),
        false => profile.save(LIMITS, &(limits, at)),
    }
}
