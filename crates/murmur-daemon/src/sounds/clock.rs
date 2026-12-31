//! The time that the rule about sounds counts with.

use std::time::{Duration, Instant, SystemTime};

use super::floor::At;

/// Counts on while the machine sleeps, and never back. A clock that somebody sets counts
/// as sleep, which does no harm.
pub(super) struct Clock {
    began: Instant,
    wall: SystemTime,
    slept: Duration,
    woke: Option<Instant>,
}

/// After it woke up, a machine needs a moment until the others are there again.
const SETTLE: Duration = Duration::from_secs(5);

impl Default for Clock {
    fn default() -> Self {
        Self {
            began: Instant::now(),
            wall: SystemTime::now(),
            slept: Duration::ZERO,
            woke: None,
        }
    }
}

impl Clock {
    pub(super) fn at(&mut self) -> At {
        let ran = self.began.elapsed() + self.slept;
        let passed = self.wall.elapsed().unwrap_or_default();
        if let Some(asleep) = passed.checked_sub(ran)
            && asleep > Duration::from_secs(2)
        {
            self.slept += asleep;
            self.woke = Some(Instant::now());
        }
        (self.began.elapsed() + self.slept).as_millis() as At
    }

    /// How long to wait before the others are asked.
    pub(super) fn settles(&mut self) -> Duration {
        self.at();
        let left = self
            .woke
            .and_then(|woke| SETTLE.checked_sub(woke.elapsed()));
        left.unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_clock_counts_a_sleep_and_never_goes_back() {
        let mut clock = Clock::default();
        let before = clock.at();
        assert_eq!(clock.settles(), Duration::ZERO);
        // As if an hour had passed that the machine did not count.
        clock.wall -= Duration::from_secs(3600);
        assert!(clock.at() >= before + 3_598_000);
        assert!(clock.settles() > Duration::from_secs(4));
        let awake = clock.at();
        clock.wall += Duration::from_secs(7200);
        assert!(clock.at() >= awake && clock.at() < awake + 1_000);
    }
}
