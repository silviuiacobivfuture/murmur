//! Limits what machines outside the session can use up, separately for the
//! user's own machines, so that a stranger cannot get in their way.

use std::{
    collections::{HashMap, HashSet},
    net::{IpAddr, SocketAddr},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use murmur_pair::{Attempts, PairError};

use crate::{
    Network,
    hub::lock,
    slots::{Slot, Slots},
};

/// Pairing connections served at once.
const PER_ADDRESS: usize = 4;
const STRANGERS: usize = 16;
const OWN: usize = 64;
/// Addresses of strangers with a limiter of their own. The rest share one, so
/// guessing from many addresses gains little.
const OWN_LIMITER: usize = 8;
/// How long the answer about who is who is reused. Asking starts a program.
const REMEMBER: Duration = Duration::from_secs(3);
/// The least time between two such questions.
const PAUSE: Duration = Duration::from_millis(300);

/// Whose connection it is, as far as its address tells.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct Guest {
    ip: IpAddr,
    /// One of this user's machines.
    pub(crate) own: bool,
}

pub(crate) struct Door {
    strangers: Arc<Slots<IpAddr>>,
    own: Arc<Slots<IpAddr>>,
    /// `None` is the limiter that further strangers share.
    attempts: Mutex<HashMap<Option<Guest>, Attempts>>,
    machines: tokio::sync::Mutex<Option<(Instant, HashSet<SocketAddr>)>>,
}

impl Default for Door {
    fn default() -> Self {
        Self {
            strangers: Slots::new(PER_ADDRESS, STRANGERS),
            own: Slots::new(PER_ADDRESS, OWN),
            attempts: Mutex::default(),
            machines: tokio::sync::Mutex::default(),
        }
    }
}

impl Door {
    /// Finds a place for a connection, which ends when the slot is dropped.
    pub(crate) async fn enter(
        &self,
        network: &Network,
        address: SocketAddr,
    ) -> Option<(Guest, Slot<IpAddr>)> {
        let guest = Guest {
            ip: address.ip(),
            own: self.is_own(network, address).await,
        };
        Some((guest, self.admit(guest)?))
    }

    fn admit(&self, guest: Guest) -> Option<Slot<IpAddr>> {
        let slots = if guest.own {
            &self.own
        } else {
            &self.strangers
        };
        slots.take(guest.ip)
    }

    async fn is_own(&self, network: &Network, address: SocketAddr) -> bool {
        let arrived = Instant::now();
        let mut known = self.machines.lock().await;
        if let Some((asked, own)) = &*known {
            let age = asked.elapsed();
            let included = network.includes(own, address);
            if *asked >= arrived || (included && age < REMEMBER) {
                return included;
            }
            // It may be new, so ask again, but not once for every stranger:
            // all that wait here meanwhile use the same answer.
            tokio::time::sleep(PAUSE.saturating_sub(age)).await;
        }
        let asked = Instant::now();
        let own = network.candidates().await.unwrap_or_default();
        let own: HashSet<_> = own.into_iter().collect();
        let included = network.includes(&own, address);
        *known = Some((asked, own));
        included
    }

    /// Which limiter counts the attempts of a guest.
    fn limiter(attempts: &HashMap<Option<Guest>, Attempts>, guest: Guest) -> Option<Guest> {
        let strangers = attempts.keys().flatten().filter(|guest| !guest.own);
        let has_own =
            guest.own || attempts.contains_key(&Some(guest)) || strangers.count() < OWN_LIMITER;
        has_own.then_some(guest)
    }

    /// Counts an attempt to give the password.
    pub(crate) fn attempt(&self, guest: Guest, now_secs: u64) -> Result<(), PairError> {
        let mut attempts = lock(&self.attempts);
        attempts.retain(|_, attempts| !attempts.is_stale(now_secs));
        let key = Self::limiter(&attempts, guest);
        attempts.entry(key).or_default().begin(now_secs)
    }

    pub(crate) fn succeeded(&self, guest: Guest) {
        let mut attempts = lock(&self.attempts);
        let key = Self::limiter(&attempts, guest);
        attempts.remove(&key);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn guest(last: u8, own: bool) -> Guest {
        let ip = [100, 64, 0, last].into();
        Guest { ip, own }
    }

    #[test]
    fn strangers_fill_only_their_own_places() {
        let door = Door::default();
        let mut places: Vec<_> = (0..PER_ADDRESS)
            .map(|_| door.admit(guest(1, false)).unwrap())
            .collect();
        assert!(door.admit(guest(1, false)).is_none());
        for last in 2..200 {
            places.extend(door.admit(guest(last, false)));
        }
        assert_eq!(places.len(), STRANGERS);
        assert!(door.admit(guest(1, true)).is_some());
        places.clear();
        assert!(door.admit(guest(1, false)).is_some());
    }

    #[test]
    fn guessing_strangers_block_neither_own_machines_nor_each_other() {
        let door = Door::default();
        let guesses = |guest| (0..20).filter(|_| door.attempt(guest, 9).is_ok()).count();
        assert_eq!(guesses(guest(1, false)), 4);
        assert_eq!(guesses(guest(2, false)), 4);
        // Many addresses together get no more than the limiters allow.
        let total: usize = (3..250).map(|last| guesses(guest(last, false))).sum();
        assert_eq!(total, 4 * (OWN_LIMITER - 2 + 1));
        assert!(door.attempt(guest(1, true), 9).is_ok());
        assert!(door.attempt(guest(1, false), 9).is_err());
        door.succeeded(guest(1, false));
        assert!(door.attempt(guest(1, false), 9).is_ok());
    }
}
