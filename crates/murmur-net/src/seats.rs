//! The rooms that one machine takes part in, behind the same port.
//!
//! The name in the TLS handshake says which room a connection is for. It is
//! derived from the room's ID and does not reveal it. Each room has its own
//! key, so its members cannot tell which others this machine is in.

use std::sync::{Arc, PoisonError, RwLock};

use aws_lc_rs::digest::{SHA256, digest};
use rustls::{
    server::{ClientHello, ResolvesServerCert},
    sign::CertifiedKey,
};

use crate::Members;

/// What versions that know of only one room ask for.
pub(crate) const FIRST: &str = "murmur";

/// The name under which a room is reached.
pub(crate) fn name(room: &[u8; 16]) -> String {
    let hash = digest(&SHA256, &[b"murmur session name".as_slice(), room].concat());
    let hash = hash.as_ref().iter().take(16);
    std::iter::once("s".to_owned())
        .chain(hash.map(|byte| format!("{byte:02x}")))
        .collect()
}

#[derive(Clone)]
pub(crate) struct Seat {
    pub(crate) number: u64,
    /// `None` while it has no room.
    pub(crate) name: Option<String>,
    pub(crate) key: Arc<CertifiedKey>,
    pub(crate) members: Arc<dyn Members>,
    /// Only whoever knows its name finds it.
    pub(crate) is_hidden: bool,
}

/// The first one also answers those that name no room.
#[derive(Default)]
pub(crate) struct Seats(RwLock<Vec<Seat>>);

impl std::fmt::Debug for Seats {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Seats")
    }
}

impl Seats {
    pub(crate) fn add(
        &self,
        key: Arc<CertifiedKey>,
        members: Arc<dyn Members>,
        is_hidden: bool,
    ) -> u64 {
        let mut seats = self.0.write().unwrap_or_else(PoisonError::into_inner);
        let number = seats.iter().map(|seat| seat.number + 1).max().unwrap_or(0);
        seats.push(Seat {
            number,
            name: None,
            key,
            members,
            is_hidden,
        });
        number
    }

    pub(crate) fn rename(&self, number: u64, name: Option<String>) {
        let mut seats = self.0.write().unwrap_or_else(PoisonError::into_inner);
        if let Some(seat) = seats.iter_mut().find(|seat| seat.number == number) {
            seat.name = name;
        }
    }

    pub(crate) fn remove(&self, number: u64) {
        let mut seats = self.0.write().unwrap_or_else(PoisonError::into_inner);
        seats.retain(|seat| seat.number != number);
    }

    pub(crate) fn find(&self, name: Option<&str>) -> Option<Seat> {
        let seats = self.0.read().unwrap_or_else(PoisonError::into_inner);
        let found = match name {
            None | Some(FIRST) => {
                let open = seats.iter().filter(|seat| !seat.is_hidden);
                open.min_by_key(|seat| seat.number)
            }
            Some(name) => seats.iter().find(|seat| seat.name.as_deref() == Some(name)),
        };
        found.cloned()
    }
}

impl ResolvesServerCert for Seats {
    /// Without a key the handshake fails, so nobody learns more than that the
    /// room is not here.
    fn resolve(&self, hello: ClientHello<'_>) -> Option<Arc<CertifiedKey>> {
        self.find(hello.server_name()).map(|seat| seat.key)
    }

    fn only_raw_public_keys(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Nobody;

    impl Members for Nobody {
        fn contains(&self, _: &murmur_core::MachineId) -> bool {
            false
        }
    }

    #[test]
    fn a_hidden_seat_never_answers_for_the_first_one() {
        let seats = Seats::default();
        let key = |seed| {
            crate::MachineKey::from_seed(&[seed; 32])
                .unwrap()
                .certified()
        };
        let hidden = seats.add(key(1), Arc::new(Nobody), true);
        seats.rename(hidden, Some("own".into()));
        assert!(seats.find(None).is_none() && seats.find(Some(FIRST)).is_none());
        let first = seats.add(key(2), Arc::new(Nobody), false);
        assert_eq!(seats.find(None).unwrap().number, first);
        assert_eq!(seats.find(Some("own")).unwrap().number, hidden);
    }

    /// Machines with other versions of murmur ask for the same name.
    #[test]
    fn the_name_on_the_network_never_changes() {
        assert_eq!(name(&[7; 16]), "s70c2d13635d0fcf351846232a0568c51");
        assert_eq!(FIRST, "murmur");
        let protocols = [crate::endpoint::ALPN_MEMBER, crate::endpoint::ALPN_PAIR];
        assert_eq!(protocols, [&b"murmur/1"[..], b"murmur-pair/1"]);
    }
}
