//! What this machine believes about time, when clocks disagree.
//!
//! A log has no gaps, so refusing one entry for its time would block all later
//! ones by the same machine. No entry is refused, then; only its time is:
//!
//! 1. A time more than `Clock::MAX_SKEW_MILLIS` ahead of the wall clock never
//!    moves this machine's clock, whether it arrives now or is read from disk.
//! 2. The history shows such an entry as written when it arrived. The signed
//!    time is kept, because the signature covers it.
//! 3. Names and teams follow the latest change by signed time, since every
//!    machine must choose the same one. A change made here is therefore signed
//!    as later than the one it replaces, however wrong that one is. Only this
//!    entry gets such a time; the clock does not move.
//! 4. Nothing a removed machine wrote counts as later than its removal.
//! 5. If this machine's own clock was ahead and has been put right, its next
//!    entries use the right time again, although they then appear to be older
//!    than its last ones. The order within a log is given by its sequence
//!    numbers alone. This waits a little, because many computers start with a
//!    clock that is slow until they reach a time server.

use murmur_core::{Clock, Timestamp};

/// How long the wall clock must contradict us before it is believed.
const SETTLE_MILLIS: u64 = 10 * 60 * 1000;

#[derive(Debug, Default)]
pub(crate) struct Time {
    clock: Clock,
    newest: Timestamp,
    behind_since: Option<u64>,
}

impl Time {
    /// Continues from the newest time in the history.
    pub(crate) fn resume(newest: Timestamp) -> Self {
        let mut time = Self::default();
        time.observe(newest, newest.millis);
        time
    }

    /// Compares the wall clock with ours. Returns true if ours was ahead and
    /// has now been put back.
    pub(crate) fn check(&mut self, wall: u64) -> bool {
        if !is_far_ahead(self.newest, wall) {
            self.behind_since = None;
            return false;
        }
        let since = self.behind_since.map_or(wall, |since| since.min(wall));
        self.behind_since = Some(since);
        if wall - since < SETTLE_MILLIS {
            return false;
        }
        *self = Self::default();
        true
    }

    pub(crate) fn stamp(&mut self, wall: u64) -> Timestamp {
        self.newest = self.clock.tick(wall);
        self.newest
    }

    pub(crate) fn observe(&mut self, remote: Timestamp, wall: u64) {
        if !is_far_ahead(remote, wall) {
            self.clock.observe(remote, wall);
            self.newest = self.newest.max(remote);
        }
    }

    /// The wall clock, unless it is known to be slow.
    pub(crate) fn present(&self, wall: u64) -> u64 {
        self.newest.millis.max(wall)
    }
}

pub(crate) fn is_far_ahead(time: Timestamp, wall: u64) -> bool {
    time.millis > wall.saturating_add(Clock::MAX_SKEW_MILLIS)
}

/// The first time after `time`, unless it is the last there is.
pub(crate) fn after(time: Timestamp) -> Option<Timestamp> {
    let Timestamp { millis, counter } = time;
    match counter.checked_add(1) {
        Some(counter) => Some(Timestamp { millis, counter }),
        None => Some(Timestamp {
            millis: millis.checked_add(1)?,
            counter: 0,
        }),
    }
}
