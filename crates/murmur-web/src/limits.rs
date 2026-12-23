//! Bounds on failed attempts and open connections, per remote address. One
//! device on the tailnet can then not lock out another.

use std::{
    collections::HashMap,
    net::IpAddr,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use tokio::time::Instant;

use crate::WebError;

const MAX_FAILURES: u32 = 10;
const WINDOW: Duration = Duration::from_secs(60);
const MAX_ADDRESSES: usize = 1024;

const MAX_CONNECTIONS: usize = 96;
/// Browsers open up to 6 per tab.
const MAX_PER_ADDRESS: usize = 24;

#[derive(Default)]
pub(crate) struct Attempts(Mutex<HashMap<IpAddr, (u32, Instant)>>);

impl Attempts {
    pub fn check(&self, from: IpAddr) -> Result<(), WebError> {
        let now = Instant::now();
        let mut failures = lock(&self.0);
        failures.retain(|_, (_, since)| now.duration_since(*since) < WINDOW);
        let retry_after_secs = match failures.get(&from) {
            Some((count, since)) if *count >= MAX_FAILURES => {
                (WINDOW - now.duration_since(*since)).as_secs() + 1
            }
            None if failures.len() >= MAX_ADDRESSES => WINDOW.as_secs(),
            _ => return Ok(()),
        };
        Err(WebError::Throttled { retry_after_secs })
    }

    pub fn failed(&self, from: IpAddr) {
        let mut failures = lock(&self.0);
        if failures.len() < MAX_ADDRESSES || failures.contains_key(&from) {
            failures.entry(from).or_insert((0, Instant::now())).0 += 1;
        }
    }
}

#[derive(Clone, Default)]
pub(crate) struct Connections(Arc<Mutex<HashMap<IpAddr, usize>>>);

/// Counts as one open connection until dropped.
pub(crate) struct Slot {
    all: Connections,
    from: IpAddr,
}

impl Connections {
    pub fn open(&self, from: IpAddr) -> Option<Slot> {
        let mut open = lock(&self.0);
        let total: usize = open.values().sum();
        let count = open.entry(from).or_default();
        if total >= MAX_CONNECTIONS || *count >= MAX_PER_ADDRESS {
            if *count == 0 {
                open.remove(&from);
            }
            return None;
        }
        *count += 1;
        Some(Slot {
            all: self.clone(),
            from,
        })
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        let mut open = lock(&self.all.0);
        if let Some(count) = open.get_mut(&self.from) {
            *count -= 1;
            if *count == 0 {
                open.remove(&self.from);
            }
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: IpAddr = IpAddr::V4(std::net::Ipv4Addr::new(100, 64, 0, 1));
    const B: IpAddr = IpAddr::V4(std::net::Ipv4Addr::new(100, 64, 0, 2));

    #[tokio::test(start_paused = true)]
    async fn guessing_is_stopped_per_address_and_for_a_while() {
        let attempts = Attempts::default();
        for _ in 0..MAX_FAILURES {
            attempts.check(A).unwrap();
            attempts.failed(A);
        }
        assert!(attempts.check(A).is_err());
        assert!(attempts.check(B).is_ok());
        tokio::time::advance(WINDOW).await;
        assert!(attempts.check(A).is_ok());
    }

    #[test]
    fn connections_are_limited_and_given_back() {
        let connections = Connections::default();
        let mut slots: Vec<_> = (0..MAX_PER_ADDRESS)
            .map(|_| connections.open(A).unwrap())
            .collect();
        assert!(connections.open(A).is_none());
        assert!(connections.open(B).is_some());
        slots.pop();
        assert!(connections.open(A).is_some());
        slots.clear();
        assert!(lock(&connections.0).is_empty());
    }
}
