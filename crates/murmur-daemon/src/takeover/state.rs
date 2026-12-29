//! What this machine remembers about open requests, and how they stand.

use std::{
    collections::{HashMap, HashSet},
    sync::Mutex,
    time::{Duration, Instant},
};

use murmur_core::MachineId;
use murmur_engine::Asked;
use murmur_proto::{EntryId, Role, RoleEnd};

use super::{
    moving::Moving,
    place::Places,
    rule::{Judge, Seen, Stage, stage},
};
use crate::{
    Timing,
    house::House,
    hub::{Active, Hub, lock, now},
    main_role::{self, reach},
    shared::MAX_AHEAD,
};

#[derive(Default)]
pub(crate) struct State(pub(super) Mutex<Inner>);

/// A machine has a key of its own in each room, which stands for that here.
#[derive(Default)]
pub(super) struct Inner {
    tracks: HashMap<(MachineId, EntryId), Track>,
    /// Rooms whose requests from before this machine started are known.
    begun: HashSet<MachineId>,
    /// Roles that this machine gave away, until the new one reports in.
    pub(super) moving: HashMap<(MachineId, Role), Moving>,
    pub(super) places: Places,
    /// The last look, by the steady clock and the other one.
    last: Option<(Instant, u64)>,
}

/// What was seen of a request since it arrived.
struct Track {
    since: Instant,
    is_left: bool,
    judge: Option<Judge>,
    lost: Option<Instant>,
}

impl Inner {
    /// Whoever sleeps is away, like one that is off. The steady clock may stand
    /// still meanwhile, so an old answer would seem to be in time.
    pub(super) fn wake(&mut self, asleep: Duration) {
        let (instant, wall) = (Instant::now(), now());
        let before = self.last.replace((instant, wall));
        let has_slept = before.is_some_and(|(at, then)| {
            let slept = Duration::from_millis(wall.saturating_sub(then));
            slept.max(instant.duration_since(at)) >= asleep
        });
        if has_slept {
            self.tracks.values_mut().for_each(|track| {
                track.is_left = true;
            });
        }
    }

    /// Whatever is open when this machine starts was asked before. Later it
    /// forgets those that have ended.
    pub(super) fn begin(&mut self, own: MachineId, open: &[Asked]) {
        if self.begun.insert(own) {
            for asked in open {
                self.tracks.insert((own, asked.id), Track::new(true));
            }
        }
        self.tracks
            .retain(|(of, id), _| *of != own || open.iter().any(|asked| asked.id == *id));
    }

    pub(super) fn has_begun(&self, own: MachineId) -> bool {
        self.begun.contains(&own)
    }

    /// Whether this machine was the one to decide, since the holder was away.
    pub(super) fn is_alone(&self, own: MachineId, request: EntryId) -> bool {
        let track = self.tracks.get(&(own, request));
        let judge = track.and_then(|track| track.judge);
        judge.is_some_and(|judge| judge.alone && judge.machine == own)
    }

    /// When a request in this room can end by itself.
    pub(super) fn due(&self, own: MachineId, timing: &Timing) -> Option<Instant> {
        let tracks = self.tracks.iter().filter(|((of, _), _)| *of == own);
        let ends = tracks.flat_map(|(_, track)| {
            let lost = track.lost.map(|since| since + timing.missing);
            [Some(track.since + timing.role_request), lost]
        });
        let moving = self.moving.iter().filter(|((of, _), _)| *of == own);
        let fails = moving.map(|(_, moving)| Some(moving.since + timing.report_in));
        let now = Instant::now();
        ends.chain(fails).flatten().filter(|at| *at > now).min()
    }

    /// How a request stands now.
    pub(super) fn stage(
        &mut self,
        house: &House,
        hub: &Hub,
        active: &Active,
        asked: &Asked,
    ) -> Stage {
        let own = active.engine.id();
        let place = main_role::place(house, hub, active, asked.role);
        let track = self.tracks.entry((own, asked.id)).or_insert_with(|| {
            // It was never closed, and only gets here now. Clocks can be wrong,
            // but hardly by a day.
            Track::new(asked.at.saturating_add(MAX_AHEAD) < now())
        });
        let mut seen = Seen {
            place,
            judge: track.judge,
            age: track.since.elapsed(),
            is_left: track.is_left,
            is_lost: false,
            by_page: None,
        };
        if let Stage::Open { judge, .. } = stage(asked, &seen, house.timing.role_request) {
            track.judge = Some(judge);
            let mut pages = asked.by_page.iter();
            // A refusal wins here as well.
            let counts = |by: MachineId| counts(house, hub, asked, judge, by);
            let answers: Vec<_> = pages
                .by_ref()
                .filter(|(by, _)| counts(*by))
                .map(|(_, allow)| *allow)
                .collect();
            seen.by_page = answers.iter().copied().min();
        }
        let is_there = |id| id == own || reach(hub, id).is_there();
        let decides = track.judge.map_or(asked.holder, |judge| judge.machine);
        if is_there(asked.to) && is_there(decides) {
            track.lost = None;
        } else {
            let since = *track.lost.get_or_insert_with(Instant::now);
            seen.is_lost = since.elapsed() >= house.timing.missing;
        }
        let stage = stage(asked, &seen, house.timing.role_request);
        // It stays over here, even if all is as before a moment later, or an old
        // answer would count again.
        let is_over = matches!(stage, Stage::Over(end) if end != RoleEnd::Expired);
        track.is_left |= is_over;
        stage
    }
}

impl Track {
    fn new(is_left: bool) -> Self {
        Self {
            since: Instant::now(),
            is_left,
            judge: None,
            lost: None,
        }
    }
}

/// Whether an answer from the page of `by` counts for both sides.
///
/// It is not enough that the entry says so. The machine that signed it must
/// serve the page now, or a program on any machine of the Human could move all
/// roles. For the main machine, that is whoever decides, or the one that stands
/// in for it and would keep the page: the Human may have no other page then, only
/// a phone. No third machine has a say.
///
/// For the place of new leads, that is whoever decides, or the main machine that
/// the Human chose. One that only stands in could have said so itself, while the
/// main machine is off. If the holder is away as well, it is enough that it has the
/// page.
pub(super) fn counts(house: &House, hub: &Hub, asked: &Asked, judge: Judge, by: MachineId) -> bool {
    let is_part = by == judge.machine
        || match asked.role {
            Role::Main => by == asked.to,
            Role::Lead => judge.alone || main_role::is_chosen_there(house),
        };
    is_part && main_role::serves_page(house, hub, by)
}

/// Whether a machine says that its page can start.
pub(super) fn is_able(hub: &Hub, machine: MachineId) -> bool {
    if machine == hub.key.id() {
        return lock(&hub.fleet.roles).able;
    }
    let facts = hub.fleet.of(machine).and_then(|facts| facts.roles);
    facts.is_some_and(|facts| main_role::may_serve(&facts))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_machine_that_slept_leaves_its_requests() {
        const LIMIT: Duration = Duration::from_secs(120);
        // The steady clock stands still during sleep on some systems, so only
        // the other one tells.
        for (minutes, is_left) in [(1, false), (3, true)] {
            let id = EntryId {
                author: MachineId([1; 32]),
                sequence: 1,
            };
            let mut inner = Inner {
                tracks: HashMap::from([((id.author, id), Track::new(false))]),
                last: Some((Instant::now(), now() - minutes * 60_000)),
                ..Inner::default()
            };
            inner.wake(LIMIT);
            assert!(inner.tracks.values().all(|track| track.is_left == is_left));
            inner.wake(LIMIT);
            assert!(inner.tracks.values().all(|track| track.is_left == is_left));
        }
    }
}
