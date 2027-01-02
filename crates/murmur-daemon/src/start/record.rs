//! What this machine counts about itself: how long murmur runs here on the network, how
//! often the connection was lost, and how often murmur started. It tells that to the other
//! machines of its Human, so that all of them find the same one for the next lead.
//!
//! A time without murmur, or asleep, counts as away. Nobody else can write any of it.

use std::{
    collections::BTreeMap,
    sync::Mutex,
    time::{Duration, Instant},
};

use murmur_proto::{MONTH_MINUTES, Record, Span, Unready, WEEK_MINUTES};
use serde::{Deserialize, Serialize};

use super::{gone::is_on_net, places};
use crate::{
    Timing,
    house::House,
    hub::{Hub, lock, now},
    profile::{Profile, RECORD},
};

const MINUTE: u64 = 60_000;
const DAY: u64 = 24 * 60 * MINUTE;
/// What is told about the last month.
const MONTH: u64 = 30;
/// A longer time without a look is a time away. A new start of murmur is shorter.
const GAP: u64 = 3 * MINUTE;
/// Days that are kept. More than a month, as a wrong clock can add some that never were.
const KEPT: usize = 60;
/// A connection that is back within this time was lost. After more, the other machine was
/// off, which is no fault of this one.
const BACK: Duration = Duration::from_secs(5 * 60);
/// Between two times that it is written down.
const SAVE: Duration = Duration::from_secs(10 * 60);
/// What is told becomes new after so many looks. So all machines have the same numbers for
/// long enough to agree.
const TOLD: u32 = 20;

/// Times are in milliseconds.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct Day {
    known: u64,
    online: u64,
    lost: u32,
    restarts: u32,
    /// How long the run was that went on at the end of it, or the longest one that ended.
    longest: u64,
}

/// By day since 1970, in the clock of this machine.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Book {
    days: BTreeMap<u64, Day>,
    /// The last look.
    last: u64,
    run: u64,
}

impl Book {
    fn day(&mut self, at: u64) -> &mut Day {
        self.days.entry(at / DAY).or_default()
    }

    /// murmur started. The very first time is no restart.
    fn start(&mut self, now: u64) {
        if self.last > 0 {
            let restarts = &mut self.day(now).restarts;
            *restarts = restarts.saturating_add(1);
        }
    }

    fn lose(&mut self, now: u64) {
        let lost = &mut self.day(now).lost;
        *lost = lost.saturating_add(1);
    }

    /// Counts the time since the last look.
    fn look(&mut self, now: u64, is_online: bool) {
        let last = std::mem::replace(&mut self.last, now);
        // The first look, or the clock was turned back.
        if last == 0 || now < last {
            return;
        }
        let passed = now - last;
        if passed > GAP {
            self.run = 0;
            // More than a month is more likely a clock than a sleep. Nothing is sure then.
            let begin = if passed > MONTH * DAY { now } else { last };
            let mut at = begin;
            while at < now {
                let end = ((at / DAY + 1) * DAY).min(now);
                let day = self.day(at);
                day.known = (day.known + end - at).min(DAY);
                at = end;
            }
        } else {
            self.run = if is_online { self.run + passed } else { 0 };
            let run = self.run;
            let day = self.day(now);
            day.known = (day.known + passed).min(DAY);
            if is_online {
                day.online = (day.online + passed).min(day.known);
            }
            day.longest = day.longest.max(run);
        }
        while self.days.len() > KEPT {
            self.days.pop_first();
        }
    }

    fn span(&self, now: u64, days: u64, most: u32) -> Span {
        let today = now / DAY;
        let mut all = Day::default();
        for (_, day) in self.days.range((today + 1).saturating_sub(days)..=today) {
            all.known += day.known;
            all.online += day.online;
            all.lost = all.lost.saturating_add(day.lost);
            all.restarts = all.restarts.saturating_add(day.restarts);
            all.longest = all.longest.max(day.longest);
        }
        let minutes = |millis: u64| u32::try_from(millis / MINUTE).unwrap_or(u32::MAX).min(most);
        let online = minutes(all.online);
        Span {
            known: minutes(all.known),
            online,
            lost: all.lost,
            restarts: all.restarts,
            // A run that began before these days counts only within them.
            longest: minutes(all.longest).min(online),
        }
    }

    fn record(&self, now: u64) -> Record {
        let minutes = u32::try_from(self.run / MINUTE).unwrap_or(u32::MAX);
        Record {
            week: self.span(now, 7, WEEK_MINUTES),
            month: self.span(now, MONTH, MONTH_MINUTES),
            run: minutes.min(MONTH_MINUTES),
            ..Record::default()
        }
    }
}

#[derive(Default)]
struct Held {
    book: Option<Book>,
    saved: Option<Instant>,
    /// The last connection was lost then.
    cut: Option<Instant>,
    was_online: bool,
    told: Option<(Instant, Record)>,
    unready: Option<Unready>,
    /// The last look at Claude Code.
    checked: Option<Instant>,
}

/// In `State`.
#[derive(Default)]
pub(super) struct Counted(Mutex<Held>);

impl Counted {
    pub(super) fn told(&self) -> Option<Record> {
        lock(&self.0).told.map(|(_, record)| record)
    }

    fn open(&self, profile: &Profile) {
        // Without a file, or with one that nobody can read, it begins empty.
        let mut book: Book = profile.load(RECORD).ok().flatten().unwrap_or_default();
        book.start(now());
        lock(&self.0).book = Some(book);
    }

    fn save(&self, profile: &Profile) {
        let book = lock(&self.0).book.clone();
        if let Some(book) = book {
            // Only the choice of a machine for a lead gets worse without it.
            let _ = profile.save(RECORD, &book);
        }
    }
}

/// The connection to another machine was lost, and maybe it was the last one.
pub(crate) fn cut(hub: &Hub) {
    let has_others = lock(&hub.links).values().any(|link| link.greeted);
    if !has_others {
        lock(&hub.fleet.starts.record.0)
            .cut
            .get_or_insert_with(Instant::now);
    }
}

fn is_connected(house: &House) -> bool {
    let mut rooms = house.rooms_and_group().into_iter();
    rooms.any(|room| lock(&room.hub.links).values().any(|link| link.greeted))
}

/// Counts, and tells the others now and then.
pub(super) fn look(house: &House) {
    let first = house.first();
    let counted = &first.hub.fleet.starts.record;
    let Ok(profile) = house.profile() else { return };
    if lock(&counted.0).book.is_none() {
        counted.open(&profile);
    }
    let is_online = house
        .rooms_and_group()
        .iter()
        .any(|room| is_on_net(&room.hub));
    let (is_back, now) = (is_connected(house), now());
    let told_for = house.timing.look * TOLD;
    let mut is_due = false;
    {
        let mut held = lock(&counted.0);
        let was_online = std::mem::replace(&mut held.was_online, is_online);
        let cut = match is_back {
            true => held.cut.take().is_some_and(|at| at.elapsed() < BACK),
            false => false,
        };
        // Its own network went. The lost connection that comes with it is the same.
        let is_lost = cut || (was_online && !is_online);
        if was_online && !is_online {
            held.cut = None;
        }
        if let Some(book) = &mut held.book {
            book.look(now, is_online);
            if is_lost {
                book.lose(now);
            }
        }
        if held.saved.is_none_or(|at| at.elapsed() >= SAVE) {
            is_due = held.saved.replace(Instant::now()).is_some();
        }
    }
    if is_due {
        counted.save(&profile);
    }
    check(house, told_for);
    if tell(&first.hub, now, told_for) {
        for room in house.rooms_and_group() {
            room.hub.changed();
        }
    }
}

/// Returns whether the others have to hear something new.
fn tell(hub: &Hub, now: u64, told_for: Duration) -> bool {
    let signs = hub.fleet.vitals.told();
    let mut held = lock(&hub.fleet.starts.record.0);
    let battery = signs.signs.battery.is_some();
    let is_same = held.told.as_ref().is_some_and(|(at, told)| {
        at.elapsed() < told_for && told.battery == battery && told.unready == held.unready
    });
    let Some(book) = held.book.as_ref().filter(|_| !is_same) else {
        return false;
    };
    let reached: Vec<_> = signs.reaches.iter().filter(|one| one.reached).collect();
    let loss: u32 = reached.iter().map(|one| u32::from(one.loss)).sum();
    let count = u32::try_from(reached.len()).unwrap_or(u32::MAX).max(1);
    let record = Record {
        // Small changes say nothing about the next days.
        memory: signs.signs.memory.min(1000) / 50 * 50,
        cpu: signs.signs.cpu.min(1000) / 100 * 100,
        battery,
        loss: u16::try_from(loss / count).unwrap_or(1000).min(1000),
        relayed: !reached.is_empty() && reached.iter().all(|one| one.direct == Some(false)),
        unready: held.unready,
        ..book.record(now)
    };
    let before = held.told.replace((Instant::now(), record));
    before.is_none_or(|(_, before)| before != record)
}

/// Looks now and then whether Claude Code could start here, if it may at all.
fn check(house: &House, every: Duration) {
    let starts = &house.first().hub.fleet.starts;
    if !*lock(&starts.for_router) {
        return;
    }
    {
        let mut held = lock(&starts.record.0);
        if held.checked.is_some_and(|at| at.elapsed() < every) {
            return;
        }
        held.checked = Some(Instant::now());
    }
    let Some(house) = house.first().hub.fleet.house() else {
        return;
    };
    house.clone().spawn(async move {
        let unready = places::unready(&house).await;
        let starts = &house.first().hub.fleet.starts;
        let before = std::mem::replace(&mut lock(&starts.record.0).unready, unready);
        if before != unready {
            starts.look.notify_one();
        }
    });
}

/// murmur stops. What was counted since the last time must not look like a time away.
pub(crate) fn keep(house: &House) {
    if let Ok(profile) = house.profile() {
        house.first().hub.fleet.starts.record.save(&profile);
    }
}

/// How long ago each start was that the log knows from the last `within`. What a wrong
/// clock put into the future is left out: `own`, by the steady clock, still holds a loop.
pub(super) fn ages(times: &[u64], own: &[tokio::time::Instant], within: Duration) -> Vec<Duration> {
    let now = now();
    let known = times.iter().filter(|at| **at <= now);
    let known = known.map(|at| Duration::from_millis(now - at));
    let mut known: Vec<_> = known.filter(|age| *age < within).collect();
    let own = own.iter().map(tokio::time::Instant::elapsed);
    let own: Vec<_> = own.filter(|age| *age < within).collect();
    if own.len() > known.len() {
        known = own;
    }
    known
}

/// Of `ages`, for starts that count against the limit of one day.
pub(super) const WITHIN: Duration = Duration::from_secs(24 * 60 * 60);
/// The same for the router.
pub(super) const WITHIN_ROUTER: Duration = Duration::from_secs(60 * 60);

/// How long a claim can still lead to something.
pub(super) fn lasts(timing: &Timing) -> u64 {
    let lasts = timing.start_silent + timing.lead_takes + timing.lead_settles;
    u64::try_from(lasts.as_millis()).unwrap_or(u64::MAX)
}

#[cfg(test)]
#[path = "record_tests.rs"]
mod tests;
