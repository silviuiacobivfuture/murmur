//! Limits what machines outside the room can use up, separately for the
//! user's own machines, so that a stranger cannot get in their way.

use std::{
    collections::HashSet,
    net::{IpAddr, SocketAddr},
    sync::Arc,
    time::{Duration, Instant},
};

use murmur_engine::Engine;
use murmur_pair::{Attempts, PairError};
use murmur_proto::{decode, encode};
use serde::{Deserialize, Serialize};

use crate::{
    DaemonError, Network,
    hub::{Hub, now},
    slots::{Slot, Slots},
};

/// Pairing connections served at once.
const PER_ADDRESS: usize = 4;
const STRANGERS: usize = 16;
const OWN: usize = 64;
/// Addresses of strangers with a limiter of their own. The rest share one, so
/// guessing from many addresses gains little.
const OWN_LIMITER: usize = 8;
/// So many wrong ones within a day are no mistake, and the Human hears of them.
const MANY: usize = 10;
const DAY_SECS: u64 = 24 * 60 * 60;
const TRIED: &str = "door_tried";
/// How long the answer about who is who is reused. Asking starts a program.
const REMEMBER: Duration = Duration::from_secs(3);
/// The least time between two such questions.
const PAUSE: Duration = Duration::from_millis(300);

/// Whose connection it is, as far as its address tells.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Guest {
    ip: IpAddr,
    /// One of this user's machines.
    pub(crate) own: bool,
}

pub(crate) struct Door {
    strangers: Arc<Slots<IpAddr>>,
    own: Arc<Slots<IpAddr>>,
    machines: tokio::sync::Mutex<Option<(Instant, HashSet<SocketAddr>)>>,
}

impl Default for Door {
    fn default() -> Self {
        Self {
            strangers: Slots::new(PER_ADDRESS, STRANGERS),
            own: Slots::new(PER_ADDRESS, OWN),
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

    pub(crate) async fn is_own(&self, network: &Network, address: SocketAddr) -> bool {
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
}

/// What was tried at the door of a room. It is stored before anything is answered, so that
/// neither a crash nor a restart gives new attempts.
#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Tried {
    /// Without a guest, it is the limiter that further strangers share.
    limits: Vec<(Option<Guest>, (u32, u64))>,
    /// The last wrong ones, by the second, oldest first.
    wrong: Vec<(IpAddr, u64)>,
}

impl Tried {
    /// Which limiter counts the attempts of a guest.
    fn limiter(&self, guest: Guest) -> Option<Guest> {
        let known = || self.limits.iter().filter_map(|(guest, _)| *guest);
        let has_own = guest.own
            || known().any(|one| one == guest)
            || known().filter(|one| !one.own).count() < OWN_LIMITER;
        has_own.then_some(guest)
    }

    /// Counts it as wrong until `succeeded`.
    fn attempt(&mut self, guest: Guest, now_secs: u64) -> Result<(), PairError> {
        self.limits
            .retain(|(_, state)| !Attempts::restore(*state).is_stale(now_secs));
        self.wrong
            .retain(|(_, at)| (at..=&at.saturating_add(DAY_SECS)).contains(&&now_secs));
        let key = self.limiter(guest);
        let place = self.limits.iter().position(|(one, _)| *one == key);
        let state = place.map(|place| self.limits.swap_remove(place).1);
        let mut attempts = Attempts::restore(state.unwrap_or_default());
        let begun = attempts.begin(now_secs);
        self.limits.push((key, attempts.state()));
        if begun.is_ok() {
            self.note_wrong(guest.ip, now_secs);
        }
        begun
    }

    fn note_wrong(&mut self, from: IpAddr, now_secs: u64) {
        self.wrong.push((from, now_secs));
        let extra = self.wrong.len().saturating_sub(MANY);
        self.wrong.drain(..extra);
    }

    fn succeeded(&mut self, guest: Guest) {
        let key = self.limiter(guest);
        self.limits.retain(|(one, _)| *one != key);
        if let Some(place) = self.wrong.iter().rposition(|(ip, _)| *ip == guest.ip) {
            self.wrong.remove(place);
        }
    }

    /// Who tried last, if there were so many in a day that it is no mistake.
    fn guesser(&self, now_secs: u64) -> Option<(IpAddr, u64)> {
        let (_, first) = self.wrong.first().filter(|_| self.wrong.len() == MANY)?;
        let (from, at) = self.wrong.last()?;
        let is_now = (*first..=first.saturating_add(DAY_SECS)).contains(&now_secs);
        is_now.then_some((*from, at * 1000))
    }
}

fn load(engine: &Engine) -> Result<Tried, DaemonError> {
    let stored = engine.setting(TRIED)?;
    let tried = stored.map(|bytes| decode(&bytes)).transpose();
    Ok(tried.map_err(|_| PairError::Internal)?.unwrap_or_default())
}

fn save(engine: &Engine, tried: &Tried) -> Result<(), DaemonError> {
    let bytes = encode(tried).map_err(|_| PairError::Internal)?;
    Ok(engine.set_setting(TRIED, &bytes)?)
}

/// Counts an attempt to give the password, or fails if there were too many.
pub(crate) fn attempt(hub: &Hub, guest: Guest) -> Result<(), DaemonError> {
    let secs = now() / 1000;
    let is_new = hub.with(|active| {
        let mut tried = load(&active.engine)?;
        let before = tried.guesser(secs).is_some();
        // Not written if it is refused, or strangers could keep the disk busy.
        tried.attempt(guest, secs)?;
        save(&active.engine, &tried)?;
        Ok::<_, DaemonError>(!before && tried.guesser(secs).is_some())
    })?;
    if is_new {
        hub.changed();
    }
    Ok(())
}

pub(crate) fn succeeded(hub: &Hub, guest: Guest) -> Result<(), DaemonError> {
    hub.with(|active| {
        let mut tried = load(&active.engine)?;
        tried.succeeded(guest);
        save(&active.engine, &tried)
    })
}

/// Notes a wrong password on the page, so that the Human hears of many. The page has a
/// pause of its own.
pub(crate) fn note_wrong(hub: &Hub, from: IpAddr) -> Result<(), DaemonError> {
    hub.with(|active| {
        let mut tried = load(&active.engine)?;
        tried.note_wrong(from, now() / 1000);
        save(&active.engine, &tried)
    })?;
    hub.changed();
    Ok(())
}

/// From where, and when, in Unix milliseconds.
pub(crate) fn guesser(engine: &Engine) -> Result<Option<(IpAddr, u64)>, DaemonError> {
    Ok(load(engine)?.guesser(now() / 1000))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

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
        let mut tried = Tried::default();
        let mut guesses = |guest| (0..20).filter(|_| tried.attempt(guest, 9).is_ok()).count();
        assert_eq!(guesses(guest(1, false)), 4);
        assert_eq!(guesses(guest(2, false)), 4);
        // Many addresses together get no more than the limiters allow.
        let total: usize = (3..250).map(|last| guesses(guest(last, false))).sum();
        assert_eq!(total, 4 * (OWN_LIMITER - 2 + 1));
        assert!(tried.attempt(guest(1, true), 9).is_ok());
        assert!(tried.attempt(guest(1, false), 9).is_err());
        // As after a restart.
        let mut tried: Tried = decode(&encode(&tried).unwrap()).unwrap();
        assert!(tried.attempt(guest(1, false), 9).is_err());
        assert!(tried.attempt(guest(200, false), 9).is_err());
        tried.succeeded(guest(1, false));
        assert!(tried.attempt(guest(1, false), 9).is_ok());
    }

    #[test]
    fn many_wrong_ones_in_a_day_are_told_and_typos_are_not() {
        let mut tried = Tried::default();
        let hour = 60 * 60;
        for at in 1..MANY as u64 {
            tried.attempt(guest(1, true), at * hour).unwrap();
        }
        tried.succeeded(guest(1, true));
        assert_eq!(tried.guesser(9 * hour), None);
        for at in [10, 11] {
            tried.attempt(guest(2, false), at * hour).unwrap();
        }
        let ip = guest(2, false).ip;
        let at = 11 * hour * 1000;
        assert_eq!(tried.guesser(11 * hour), Some((ip, at)));
        // The oldest one is a day old.
        assert_eq!(tried.guesser(25 * hour + 1), None);
        assert!(tried.wrong.len() <= MANY);
    }
}
