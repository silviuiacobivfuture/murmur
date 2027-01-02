//! Which machine sends which part of a file, if several have it. It counts in chunks and
//! knows nothing of the network.
//!
//! A machine is asked for a file from some place on, and sends until it is told to stop. So
//! each has one run of chunks. Whoever has nothing to do takes the later half of the run
//! that would take longest, or all of one that stands still.

use std::{
    collections::BTreeMap,
    ops::Range,
    time::{Duration, Instant},
};

/// Nothing came for this long, so another machine gets what is left.
pub(super) const QUIET: Duration = Duration::from_secs(5);
/// Another request is not worth it for what takes less than this.
const WORTH: Duration = Duration::from_secs(1);

#[derive(Debug)]
struct Run {
    /// The next one to come.
    at: u64,
    end: u64,
    came: u64,
    began: Instant,
    heard: Instant,
}

impl Run {
    fn is_quiet(&self, now: Instant) -> bool {
        now.duration_since(self.heard) >= QUIET
    }

    /// How long the rest takes. Before the first chunk nobody knows, so it counts as long.
    fn left(&self, now: Instant) -> Duration {
        let left = u32::try_from(self.end - self.at).unwrap_or(u32::MAX);
        let took = now.duration_since(self.began);
        let each = match u32::try_from(self.came).unwrap_or(u32::MAX) {
            0 => took.max(WORTH),
            came => took / came,
        };
        each.saturating_mul(left)
    }
}

#[derive(Debug)]
pub(super) struct Plan {
    /// What nobody sends.
    free: Vec<Range<u64>>,
    /// By the number of who receives it.
    runs: BTreeMap<usize, Run>,
}

impl Plan {
    pub(super) fn new(missing: Vec<Range<u64>>) -> Self {
        Self {
            free: missing,
            runs: BTreeMap::new(),
        }
    }

    pub(super) fn is_done(&self) -> bool {
        self.free.is_empty() && self.runs.is_empty()
    }

    /// From where somebody with nothing to do should ask, if that is worth it now.
    pub(super) fn next(&self, now: Instant) -> Option<u64> {
        if let Some(from) = self.free.iter().map(|free| free.start).min() {
            return Some(from);
        }
        if let Some(run) = self.runs.values().find(|run| run.is_quiet(now)) {
            return Some(run.at);
        }
        let halves = self.runs.values().filter(|run| run.end - run.at > 1);
        let longest = halves.max_by_key(|run| run.left(now))?;
        // The next chunk is on its way already, so it stays with its run.
        let middle = longest.at + (longest.end - longest.at).div_ceil(2);
        (longest.left(now) >= WORTH).then_some(middle)
    }

    /// Gives `who` what begins there. `None` if it went to somebody else meanwhile, or
    /// came. The second value is who has nothing to wait for any more.
    pub(super) fn take(&mut self, who: usize, from: u64, now: Instant) -> Option<Option<usize>> {
        let (end, stopped) = if let Some(at) = self.free.iter().position(|f| f.contains(&from)) {
            let free = self.free.swap_remove(at);
            if free.start < from {
                self.free.push(free.start..from);
            }
            (free.end, None)
        } else {
            let mut runs = self.runs.iter_mut();
            let (&other, run) = runs.find(|(_, run)| (run.at..run.end).contains(&from))?;
            let end = run.end;
            if from > run.at {
                run.end = from;
                (end, None)
            } else if run.is_quiet(now) {
                self.runs.remove(&other);
                (end, Some(other))
            } else {
                return None;
            }
        };
        let run = Run {
            at: from,
            end,
            came: 0,
            began: now,
            heard: now,
        };
        self.runs.insert(who, run);
        Some(stopped)
    }

    pub(super) fn has_run(&self, who: usize) -> bool {
        self.runs.contains_key(&who)
    }

    /// The chunk that `who` waits for, until its run is over.
    pub(super) fn wanted(&mut self, who: usize) -> Option<u64> {
        let run = self.runs.get(&who)?;
        if run.at < run.end {
            return Some(run.at);
        }
        self.runs.remove(&who);
        None
    }

    /// That chunk is there.
    pub(super) fn came(&mut self, who: usize, now: Instant) {
        if let Some(run) = self.runs.get_mut(&who) {
            run.at += 1;
            run.came += 1;
            run.heard = now;
        }
    }

    /// `who` sends nothing more. The rest is for the others.
    pub(super) fn give_back(&mut self, who: usize) {
        if let Some(run) = self.runs.remove(&who)
            && run.at < run.end
        {
            self.free.push(run.at..run.end);
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
#[allow(clippy::single_range_in_vec_init)]
mod tests {
    use super::*;

    const SECOND: Duration = Duration::from_secs(1);

    /// `who` gets this many chunks, one in each `each`.
    fn get(plan: &mut Plan, who: usize, count: u64, now: &mut Instant, each: Duration) -> Vec<u64> {
        let mut got = Vec::new();
        for _ in 0..count {
            let Some(chunk) = plan.wanted(who) else {
                break;
            };
            *now += each;
            plan.came(who, *now);
            got.push(chunk);
        }
        got
    }

    #[test]
    fn two_share_a_file_and_every_chunk_comes_once() {
        let (mut plan, mut now) = (Plan::new(vec![0..100]), Instant::now());
        assert_eq!(plan.next(now), Some(0));
        assert_eq!(plan.take(0, 0, now), Some(None));
        assert_eq!(plan.next(now), Some(50));
        assert_eq!(plan.take(1, 50, now), Some(None));
        let mut all = Vec::new();
        while !plan.is_done() {
            for (who, speed) in [(0, 1), (1, 7)] {
                let got = get(&mut plan, who, speed, &mut now, SECOND / 10);
                if got.is_empty()
                    && plan.wanted(who).is_none()
                    && let Some(from) = plan.next(now)
                {
                    plan.take(who, from, now).unwrap();
                }
                all.extend(got);
            }
        }
        // The fast one had more of them than the half that it began with.
        all.sort_unstable();
        assert_eq!(all, (0..100).collect::<Vec<_>>());
    }

    #[test]
    fn a_silent_one_loses_all_and_a_slow_one_half() {
        let (mut plan, mut now) = (Plan::new(vec![0..10]), Instant::now());
        plan.take(0, 0, now).unwrap();
        get(&mut plan, 0, 2, &mut now, SECOND);
        assert_eq!(plan.next(now), Some(6));
        // Its next chunk is not for others yet.
        assert_eq!(plan.take(1, 2, now), None);
        now += QUIET;
        assert_eq!(plan.next(now), Some(2));
        assert_eq!(plan.take(1, 2, now), Some(Some(0)));
        assert_eq!(plan.wanted(0), None);
        assert_eq!(get(&mut plan, 1, 20, &mut now, SECOND).len(), 8);
        assert_eq!(plan.wanted(1), None);
        assert!(plan.is_done());
    }

    #[test]
    fn what_was_given_back_and_holes_come_first() {
        let (mut plan, now) = (Plan::new(vec![3..5, 8..9]), Instant::now());
        plan.take(0, 3, now).unwrap();
        plan.came(0, now);
        plan.give_back(0);
        for from in [4, 8] {
            assert_eq!(plan.next(now), Some(from));
            plan.take(1, from, now).unwrap();
            plan.came(1, now);
            assert_eq!(plan.wanted(1), None);
        }
        assert!(plan.is_done());
    }

    #[test]
    fn the_end_of_a_fast_one_is_not_worth_another_request() {
        let (mut plan, mut now) = (Plan::new(vec![0..40]), Instant::now());
        plan.take(0, 0, now).unwrap();
        get(&mut plan, 0, 20, &mut now, SECOND / 100);
        assert_eq!(plan.next(now), None);
    }
}
