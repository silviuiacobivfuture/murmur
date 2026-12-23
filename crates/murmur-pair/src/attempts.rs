//! Limits password guessing. The caller supplies the time.

use crate::PairError;

const FREE_FAILURES: u32 = 3;
const MAX_DELAY_SECS: u64 = 15 * 60;
const FORGET_SECS: u64 = 24 * 60 * 60;

/// Whoever keeps several limiters must bound their number, or guessing from many
/// places at once gains something.
#[derive(Debug, Default)]
pub struct Attempts {
    failures: u32,
    blocked_until: u64,
}

impl Attempts {
    /// Restores what `state` returned, so that a restart does not reset it.
    pub fn restore((failures, blocked_until): (u32, u64)) -> Self {
        Self {
            failures,
            blocked_until,
        }
    }

    pub fn state(&self) -> (u32, u64) {
        (self.failures, self.blocked_until)
    }

    /// Whether the last attempt was so long ago that it need not be remembered.
    pub fn is_stale(&self, now_secs: u64) -> bool {
        now_secs > self.blocked_until.saturating_add(FORGET_SECS)
    }

    /// Call before answering. Counts the attempt as failed until `succeeded`,
    /// so a peer that disconnects early is still counted.
    pub fn begin(&mut self, now_secs: u64) -> Result<(), PairError> {
        // A clock that was set back must not block for longer than the maximum.
        self.blocked_until = self
            .blocked_until
            .min(now_secs.saturating_add(MAX_DELAY_SECS));
        if now_secs < self.blocked_until {
            return Err(PairError::Throttled {
                retry_after_secs: self.blocked_until - now_secs,
            });
        }
        self.failures = self.failures.saturating_add(1);
        if self.failures > FREE_FAILURES {
            let doublings = (self.failures - FREE_FAILURES).min(10);
            let delay = (1_u64 << doublings).min(MAX_DELAY_SECS);
            self.blocked_until = now_secs.saturating_add(delay);
        } else {
            self.blocked_until = now_secs;
        }
        Ok(())
    }

    pub fn succeeded(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typos_are_free_and_guessing_is_slow() {
        let mut attempts = Attempts::default();
        for _ in 0..FREE_FAILURES {
            assert!(attempts.begin(100).is_ok());
        }
        assert!(attempts.begin(100).is_ok());
        assert!(matches!(
            attempts.begin(100),
            Err(PairError::Throttled {
                retry_after_secs: 2
            })
        ));
        assert!(attempts.begin(102).is_ok());
    }

    #[test]
    fn a_restart_or_a_clock_set_back_keeps_the_limit_sane() {
        let mut attempts = Attempts::default();
        for _ in 0..=FREE_FAILURES {
            assert!(attempts.begin(9_000).is_ok());
        }
        let mut restored = Attempts::restore(attempts.state());
        assert!(restored.begin(9_000).is_err());
        assert!(!restored.is_stale(9_000) && restored.is_stale(200_000));
        assert!(restored.begin(100).is_err());
        assert!(restored.begin(100 + MAX_DELAY_SECS).is_ok());
    }

    #[test]
    fn a_day_of_guessing_stays_small_and_success_resets() {
        let mut attempts = Attempts::default();
        let guesses = (0..86_400).filter(|&t| attempts.begin(t).is_ok()).count();
        assert!(guesses < 120, "{guesses} guesses allowed");
        attempts.succeeded();
        assert!(attempts.begin(86_400).is_ok());
        assert!(attempts.begin(86_400).is_ok());
    }
}
