//! How long to leave a machine alone after a connection to it failed.

use std::time::{Duration, Instant};

use murmur_net::NetError;

use crate::DaemonError;

/// A connection that lasted this long was useful, so the next failure starts
/// again with a short wait.
pub(crate) const USEFUL: Duration = Duration::from_secs(10);
const FIRST: Duration = Duration::from_secs(1);
const MAX: Duration = Duration::from_secs(30);
/// For problems that waiting does not solve.
const LASTING_FIRST: Duration = Duration::from_secs(30);
const LASTING_MAX: Duration = Duration::from_secs(600);

#[derive(Debug, Default)]
pub(crate) struct Hold {
    failures: u32,
    until: Option<Instant>,
    /// Shown in the status while there is no connection.
    pub(crate) problem: Option<DaemonError>,
    /// Whether the Human was told about this problem.
    pub(crate) told: bool,
}

/// Whether only the Human can solve this.
pub(crate) fn is_lasting(error: &DaemonError) -> bool {
    use NetError::{Incompatible, NotMember, Outdated};
    matches!(
        error,
        DaemonError::Net(NotMember | Incompatible | Outdated { .. })
    )
}

impl Hold {
    pub(crate) fn fail(&mut self, problem: Option<DaemonError>, now: Instant) {
        let lasting = problem.as_ref().is_some_and(is_lasting);
        let (first, max) = if lasting {
            (LASTING_FIRST, LASTING_MAX)
        } else {
            (FIRST, MAX)
        };
        let doublings = self.failures.min(10);
        self.failures = self.failures.saturating_add(1);
        self.until = Some(now + (first * (1 << doublings)).min(max));
        // A lost connection explains less than what went wrong before it.
        if problem.is_some() {
            self.told &= self.problem == problem;
            self.problem = problem;
        }
    }

    /// The time left to wait, if any.
    pub(crate) fn left(&self, now: Instant) -> Option<Duration> {
        let left = self.until?.checked_duration_since(now)?;
        (!left.is_zero()).then_some(left)
    }

    /// The other machine accepted this one after all.
    pub(crate) fn accepted(&mut self) {
        if self.problem.as_ref().is_some_and(is_lasting) {
            *self = Self::default();
        }
    }

    /// Allows an attempt now, unless waiting was not the solution anyway.
    pub(crate) fn hurry(&mut self) {
        if !self.problem.as_ref().is_some_and(is_lasting) {
            self.until = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wait(hold: &mut Hold, problem: Option<DaemonError>) -> u64 {
        let now = Instant::now();
        hold.fail(problem, now);
        hold.left(now).unwrap().as_secs()
    }

    #[test]
    fn repeated_failures_wait_longer_up_to_a_limit() {
        let mut hold = Hold::default();
        let waits: Vec<_> = (0..7).map(|_| wait(&mut hold, None)).collect();
        assert_eq!(waits, [1, 2, 4, 8, 16, 30, 30]);
        hold.hurry();
        assert_eq!(hold.left(Instant::now()), None);
    }

    #[test]
    fn a_refusal_waits_much_longer_and_ends_when_accepted() {
        let refused = || Some(DaemonError::Net(NetError::NotMember));
        let mut hold = Hold::default();
        assert_eq!(wait(&mut hold, refused()), 30);
        hold.told = true;
        assert_eq!(wait(&mut hold, refused()), 60);
        assert!(hold.told, "the same problem is shown once");
        assert_eq!(wait(&mut hold, None), 4);
        assert!(hold.problem.is_some());
        hold.hurry();
        assert!(hold.left(Instant::now()).is_some());
        hold.accepted();
        assert!(hold.problem.is_none() && hold.left(Instant::now()).is_none());
        let other = DaemonError::Net(NetError::Outdated { here: true });
        hold.told = true;
        wait(&mut hold, Some(other));
        assert!(!hold.told, "a new problem is shown");
    }
}
