//! Which devices reached the page. Whoever helps a phone that cannot connect
//! has to know whether it ever got here.

use std::{
    net::IpAddr,
    sync::{Mutex, PoisonError},
    time::SystemTime,
};

use murmur_proto::Visit;

use crate::codes::unix_millis;

const MAX: usize = 8;
/// Milliseconds between two reports about the same address.
const QUIET: u64 = 30_000;

/// The last visit of each address, latest first.
#[derive(Default)]
pub(crate) struct Visits(Mutex<Vec<Visit>>);

impl Visits {
    /// Returns whether this address is new, or was away for a while.
    pub fn note(&self, address: IpAddr) -> bool {
        let at = unix_millis(SystemTime::now());
        let mut all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let last = all.iter().find(|visit| visit.address == address);
        let is_news = last.is_none_or(|visit| at.saturating_sub(visit.at) > QUIET);
        all.retain(|visit| visit.address != address);
        all.insert(0, Visit { address, at });
        all.truncate(MAX);
        is_news
    }

    pub fn list(&self) -> Vec<Visit> {
        let all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        all.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_address_is_kept_once_and_the_latest_come_first() {
        let visits = Visits::default();
        let address = |n: u8| IpAddr::from([100, 64, 0, n]);
        for n in 0..20 {
            assert!(visits.note(address(n)));
        }
        assert!(!visits.note(address(15)));
        let seen: Vec<_> = visits.list().iter().map(|visit| visit.address).collect();
        assert_eq!(seen.len(), MAX);
        assert_eq!(seen[..2], [address(15), address(19)]);
    }
}
