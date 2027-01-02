//! What an agent at a limit still gets, and whether one more may begin.

use std::time::{Duration, Instant};

use murmur_engine::Engine;
use murmur_proto::{AgentStatus, Item, LimitKind};

use super::{
    Busy, is_word,
    meter::{Held, load, save},
};
use crate::hub::{Active, Hub, lock, now};

/// An agent that was woken counts as at work for this long, until its Claude says so.
const WAKES: Duration = Duration::from_secs(60);

/// Agents of the Human that work in this room now, without one of them.
fn working(engine: &Engine, without: Option<&str>) -> u32 {
    let own = without.and_then(|session| engine.agents_where(|one| one == session).pop());
    let here = engine.agents().into_iter();
    let here = here.filter(|agent| Some(&agent.name) != own.as_ref());
    let machines = engine.machines().into_iter().map(|(id, _)| id);
    let others = machines.filter(|id| *id != engine.id() && engine.is_same_human(*id));
    let there = others.flat_map(|id| engine.agents_on(id));
    let all = here.chain(there);
    let count = all.filter(|agent| agent.status == AgentStatus::Working);
    u32::try_from(count.count()).unwrap_or(u32::MAX)
}

fn place(hub: &Hub) -> usize {
    std::ptr::from_ref(hub) as usize
}

impl Busy {
    fn forget_old(&mut self, engine: Option<&Engine>) {
        self.woken.retain(|session, since| {
            // Once it works, it is counted as such.
            let works = engine.is_some_and(|engine| {
                let names = engine.agents_where(|one| one == session);
                let agents = engine.agents().into_iter();
                let mut its = agents.filter(|agent| names.contains(&agent.name));
                its.any(|agent| agent.status == AgentStatus::Working)
            });
            since.elapsed() < WAKES && !works
        });
    }

    fn all(&self, without: &str) -> u32 {
        let woken = self.woken.keys().filter(|one| *one != without).count();
        let woken = u32::try_from(woken).unwrap_or(u32::MAX);
        self.working.saturating_add(woken)
    }
}

/// Notes how many work here, for the other rooms. `rooms`: those that are still there.
pub(super) fn note(hub: &Hub, active: &Active) {
    let mut all = lock(&hub.fleet.at_work.rooms);
    let busy = all.entry(place(hub)).or_default();
    busy.working = working(&active.engine, None);
    busy.forget_old(Some(&active.engine));
}

pub(super) fn forget_rooms(hub: &Hub, rooms: &[usize]) {
    let mut all = lock(&hub.fleet.at_work.rooms);
    all.retain(|place, _| rooms.contains(place));
}

pub(super) fn place_of(hub: &Hub) -> usize {
    place(hub)
}

/// Whether one more agent may begin now. If so, its place is kept for a moment, so that two
/// that are woken at once do not both take the last one.
fn takes_place(hub: &Hub, engine: &Engine, session: &str) -> Result<(), (u32, u32)> {
    let (room, every) = engine.at_once();
    if (room, every) == (None, None) {
        return Ok(());
    }
    let mut all = lock(&hub.fleet.at_work.rooms);
    let here = all.entry(place(hub)).or_default();
    here.working = working(engine, Some(session));
    here.forget_old(Some(engine));
    let in_room = here.all(session);
    let in_all = all
        .values_mut()
        .map(|busy| {
            busy.forget_old(None);
            busy.all(session)
        })
        .fold(0, u32::saturating_add);
    let is_full = |most: Option<u32>, count| most.filter(|most| count >= *most);
    if let Some(most) = is_full(room, in_room) {
        return Err((most, in_room));
    }
    if let Some(most) = is_full(every, in_all) {
        return Err((most, in_all));
    }
    let here = all.entry(place(hub)).or_default();
    here.woken.insert(session.to_owned(), Instant::now());
    Ok(())
}

/// Whether an agent that rests may be woken for something that is no word of the Human.
pub(crate) fn may_wake(hub: &Hub, active: &Active, session: &str) -> bool {
    let engine = &active.engine;
    let mut all = load(engine);
    if all
        .get(session)
        .is_some_and(super::meter::Meter::is_stopped)
    {
        return false;
    }
    let full = takes_place(hub, engine, session).err();
    let known = all
        .get(session)
        .and_then(|meter| meter.held(LimitKind::AtOnce));
    if full.is_none() && known.is_none() {
        return true;
    }
    let passed = engine
        .agents_where(|one| one == session)
        .pop()
        .and_then(|name| engine.went_on(&name, LimitKind::AtOnce));
    let may_go = known.is_some_and(|held| passed.is_some_and(|passed| passed >= held.since));
    let before = all.clone();
    let meter = all.entry(session.to_owned()).or_default();
    match full.filter(|_| !may_go) {
        None => meter.release(LimitKind::AtOnce),
        Some((most, used)) => match meter
            .held
            .iter_mut()
            .find(|held| held.limit == LimitKind::AtOnce)
        {
            Some(held) => (held.most, held.used) = (most, used),
            None => meter.held.push(Held {
                limit: LimitKind::AtOnce,
                most,
                used,
                since: passed.map_or(now(), |passed| now().max(passed.saturating_add(1))),
                until: None,
            }),
        },
    }
    let is_held = meter.held(LimitKind::AtOnce).is_some();
    // Without a note nobody would hear why it waits. The next look writes it.
    let _ = (all != before).then(|| save(engine, &all));
    !is_held
}

/// Takes out what an agent does not get now. Returns whether it is at a limit, so that it
/// hears nothing of tasks either. `waking`: it rests, and a message would begin a turn.
pub(crate) fn stops(
    hub: &Hub,
    active: &Active,
    session: &str,
    waking: bool,
    items: &mut Vec<Item>,
) -> bool {
    let engine = &active.engine;
    let has_word = items.iter().any(is_word);
    let meter = load(engine).remove(session);
    let is_stopped = meter.as_ref().is_some_and(super::meter::Meter::is_stopped);
    let wakes = waking && !items.is_empty() && !has_word && !is_stopped;
    let is_held = is_stopped || (wakes && !may_wake(hub, active, session));
    let before = items.len();
    if is_held {
        items.retain(is_word);
    }
    let waits = u32::try_from(before - items.len()).unwrap_or(u32::MAX);
    // Read again, since `may_wake` can have written.
    let mut all = load(engine);
    if let Some(meter) = all.get_mut(session)
        && meter.waits != waits
    {
        meter.waits = waits;
        let _ = save(engine, &all);
        // The Human sees on every machine that something waits.
        hub.changed_inside();
    }
    is_held
}
