//! Counts the requests with one key, so that Plane seldom has to refuse one.
//!
//! Plane keeps the times of the last 60 requests with a key and refuses another
//! while the oldest is younger than a minute. Refused ones do not count.

use std::{
    collections::VecDeque,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

use crate::{ApiKey, PlaneError};

const WINDOW: Duration = Duration::from_secs(60);

#[derive(Debug, Default)]
struct Sent {
    times: VecDeque<Instant>,
    /// Nothing is sent before this.
    closed: Option<Instant>,
    /// What other machines with the same key leave for this process, in a minute.
    share: Option<usize>,
}

impl Sent {
    /// How long until the next request may leave. Nothing means now.
    fn wait(&mut self, now: Instant, per_minute: usize) -> Duration {
        while self.times.front().is_some_and(|at| *at + WINDOW <= now) {
            self.times.pop_front();
        }
        let full = match self.times.front() {
            Some(oldest) if self.times.len() >= per_minute.max(1) => Some(*oldest + WINDOW),
            _ => None,
        };
        let until = full.max(self.closed);
        until.map_or(Duration::ZERO, |until| until.saturating_duration_since(now))
    }

    /// The server says that no request is left. The first place is free when our
    /// oldest request is a minute old, or before, if others used the key.
    fn empty(&mut self, now: Instant) {
        let oldest = self.times.front().copied().unwrap_or(now);
        self.close(oldest + WINDOW);
    }

    fn close(&mut self, until: Instant) {
        self.closed = self.closed.max(Some(until));
    }
}

/// The requests of all clients in this process that use the same key.
#[derive(Debug, Default)]
pub(crate) struct Meter(Mutex<Sent>);

type Known = Vec<(ApiKey, Arc<Meter>)>;

impl Meter {
    pub fn of(key: &ApiKey) -> Arc<Self> {
        static ALL: Mutex<Known> = Mutex::new(Vec::new());
        let mut all = ALL.lock().unwrap_or_else(PoisonError::into_inner);
        // A client that was made anew must not forget what the last one sent.
        all.retain(|(_, meter)| Arc::strong_count(meter) > 1 || !meter.is_idle());
        if let Some((_, meter)) = all.iter().find(|(known, _)| known == key) {
            return meter.clone();
        }
        let meter = Arc::new(Self::default());
        all.push((key.clone(), meter.clone()));
        meter
    }

    fn is_idle(&self) -> bool {
        let now = Instant::now();
        let sent = self.sent();
        sent.closed.is_none_or(|until| until <= now)
            && sent.times.back().is_none_or(|last| *last + WINDOW <= now)
    }

    fn sent(&self) -> MutexGuard<'_, Sent> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Waits until a request may leave, and counts it. `patience` is what is left
    /// of the time that the whole call may wait.
    pub fn enter(&self, per_minute: usize, patience: &mut Duration) -> Result<(), PlaneError> {
        loop {
            let now = Instant::now();
            let mut sent = self.sent();
            let allowed = sent.share.map_or(per_minute, |share| share.min(per_minute));
            let wait = sent.wait(now, allowed);
            if wait.is_zero() {
                sent.times.push_back(now);
                return Ok(());
            }
            drop(sent);
            *patience = patience.checked_sub(wait).ok_or(PlaneError::RateLimit {
                seconds: wait.as_secs() + 1,
            })?;
            std::thread::sleep(wait);
        }
    }

    /// From now on no more than this in any minute, whatever a client may do.
    pub fn share(&self, per_minute: usize) {
        self.sent().share = Some(per_minute);
    }

    /// The server allows no further request for now.
    pub fn empty(&self) {
        self.sent().empty(Instant::now());
    }

    /// The server refused a request, and named the time to wait if it was kind.
    pub fn refused(&self, wait: Option<Duration>) {
        let now = Instant::now();
        let mut sent = self.sent();
        // It did not count.
        sent.times.pop_back();
        let wait = wait.unwrap_or(Duration::from_secs(10));
        sent.close(now + wait.clamp(Duration::from_secs(1), WINDOW));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn never_more_than_allowed_in_any_minute() {
        let start = Instant::now();
        let mut sent = Sent::default();
        let mut now = start;
        let mut times = Vec::new();
        for turn in 0..200_u32 {
            now += Duration::from_millis(u64::from(turn % 7) * 150);
            now += sent.wait(now, 60);
            assert!(sent.wait(now, 60).is_zero());
            sent.times.push_back(now);
            times.push(now);
        }
        for pair in times.windows(61) {
            assert!(pair[60] - pair[0] >= WINDOW);
        }
    }

    #[test]
    fn what_the_server_says_counts_too() {
        let now = Instant::now();
        let mut sent = Sent::default();
        sent.times.push_back(now);
        let later = now + Duration::from_secs(20);
        sent.empty(later);
        assert_eq!(sent.wait(later, 60), Duration::from_secs(40));
        sent.close(later);
        assert_eq!(sent.wait(later, 60), Duration::from_secs(40));
    }

    #[test]
    fn a_smaller_share_counts_for_every_client() {
        let meter = Meter::default();
        meter.share(2);
        let mut patience = Duration::ZERO;
        meter.enter(60, &mut patience).unwrap();
        meter.enter(60, &mut patience).unwrap();
        assert!(meter.enter(60, &mut patience).is_err());
        // It never gives more than the client may do.
        meter.share(1_000);
        assert!(meter.enter(2, &mut patience).is_err());
        meter.enter(3, &mut patience).unwrap();
    }

    #[test]
    fn clients_with_one_key_share_and_others_do_not() {
        let key = ApiKey::new("shared").unwrap();
        let first = Meter::of(&key);
        assert!(Arc::ptr_eq(&first, &Meter::of(&key.clone())));
        assert!(!Arc::ptr_eq(
            &first,
            &Meter::of(&ApiKey::new("other").unwrap())
        ));
        let mut patience = Duration::from_secs(5);
        first.enter(1, &mut patience).unwrap();
        let error = first.enter(1, &mut patience).unwrap_err();
        assert!(matches!(error, PlaneError::RateLimit { seconds: 50..=61 }));
    }
}
