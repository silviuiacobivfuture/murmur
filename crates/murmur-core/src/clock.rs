//! Hybrid logical clock: wall time that never runs backwards across peers.

use serde::{Deserialize, Serialize};

#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub struct Timestamp {
    pub millis: u64,
    pub counter: u32,
}

impl Timestamp {
    fn next(self) -> Self {
        match self.counter.checked_add(1) {
            Some(counter) => Self { counter, ..self },
            None => Self {
                millis: self.millis.saturating_add(1),
                counter: 0,
            },
        }
    }
}

/// The caller supplies wall time, which keeps this type free of I/O.
#[derive(Debug, Default)]
pub struct Clock {
    last: Timestamp,
}

impl Clock {
    /// Peers further ahead than this do not move the local clock.
    pub const MAX_SKEW_MILLIS: u64 = 5 * 60 * 1000;

    /// Stamps a local event.
    pub fn tick(&mut self, now_millis: u64) -> Timestamp {
        let wall = Timestamp {
            millis: now_millis,
            counter: 0,
        };
        self.last = if wall > self.last {
            wall
        } else {
            self.last.next()
        };
        self.last
    }

    /// Accounts for a timestamp received from a peer.
    pub fn observe(&mut self, remote: Timestamp, now_millis: u64) {
        if remote.millis <= now_millis.saturating_add(Self::MAX_SKEW_MILLIS) {
            self.last = self.last.max(remote);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reply_sorts_after_message_from_a_fast_clock() {
        let mut clock = Clock::default();
        let remote = Timestamp {
            millis: 2_000,
            counter: 7,
        };
        clock.observe(remote, 1_000);
        assert!(clock.tick(1_001) > remote);
    }

    #[test]
    fn never_repeats_when_wall_time_goes_back() {
        let mut clock = Clock::default();
        let first = clock.tick(5_000);
        assert!(clock.tick(4_000) > first);
    }

    #[test]
    fn ignores_a_wildly_wrong_peer() {
        let mut clock = Clock::default();
        clock.observe(
            Timestamp {
                millis: u64::MAX,
                counter: 0,
            },
            1_000,
        );
        assert_eq!(clock.tick(1_000).millis, 1_000);
    }
}
