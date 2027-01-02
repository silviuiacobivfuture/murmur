//! What a machine keeps for https: whether the Human wants it, its key and its
//! certificates. It is in the settings of the group of the Human's machines. Those are
//! encrypted, never sent, and no part of the log.

use std::{net::IpAddr, time::Duration};

use murmur_engine::{Engine, EngineError};
use murmur_proto::PageAuthority;
use serde::{Deserialize, Serialize};

use crate::{DaemonError, shared};

const NAME: &str = "phone_app";
/// A machine asks for a new certificate this long before the last one ends. Until
/// then phones can get to know the new authority, while the old one still counts.
pub(super) const RENEW: u64 = Duration::from_secs(60 * 24 * 60 * 60).as_millis() as u64;

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Kept {
    pub(super) wanted: bool,
    pub(super) changed: u64,
    /// The key for which this machine asks for a certificate.
    pub(super) asked: Option<Vec<u8>>,
    certificates: Vec<Certificate>,
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Certificate {
    pub(super) address: IpAddr,
    /// The key that belongs to it.
    pub(super) secret: Vec<u8>,
    pub(super) certificate: Vec<u8>,
    pub(super) authority: PageAuthority,
}

impl Kept {
    /// Those that a phone accepts at this address now. The page uses the one that
    /// ends first, since phones know that one the longest.
    pub(super) fn usable(&self, address: IpAddr, now: u64) -> Vec<&Certificate> {
        let is_usable = |one: &&Certificate| one.address == address && one.authority.until > now;
        let mut usable: Vec<_> = self.certificates.iter().filter(is_usable).collect();
        usable.sort_by_key(|one| one.authority.until);
        usable
    }

    /// Whether it is time for a new one.
    pub(super) fn needs(&self, address: IpAddr, now: u64) -> bool {
        let last = self.usable(address, now).pop();
        last.is_none_or(|last| last.authority.until <= now + RENEW)
    }

    /// Adds a new one, and forgets those that are of no use any more.
    pub(super) fn take(&mut self, new: Certificate, address: IpAddr, now: u64) {
        self.certificates
            .retain(|one| one.address == address && one.authority.until > now);
        self.certificates.push(new);
        self.asked = None;
    }
}

/// As JSON, so that later versions can add to it.
pub(super) fn load(engine: &Engine) -> Result<Kept, DaemonError> {
    let stored = shared::load::<String>(engine, NAME)?;
    let Some((_, text)) = stored.filter(|(_, text)| !text.is_empty()) else {
        return Ok(Kept::default());
    };
    Ok(serde_json::from_str(&text).map_err(|_| EngineError::Internal)?)
}

pub(super) fn is_there(engine: &Engine) -> Result<bool, DaemonError> {
    Ok(shared::load::<String>(engine, NAME)?.is_some())
}

pub(super) fn save(engine: &Engine, kept: &Kept) -> Result<(), DaemonError> {
    let text = serde_json::to_string(kept).map_err(|_| EngineError::Internal)?;
    shared::save_here(engine, NAME, &text)
}

pub(super) fn forget(engine: &Engine) -> Result<(), DaemonError> {
    match shared::load::<String>(engine, NAME)? {
        Some((_, text)) if !text.is_empty() => shared::save_here(engine, NAME, &""),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    const DAY: u64 = 24 * 60 * 60 * 1000;

    fn one(address: &str, until: u64) -> Certificate {
        Certificate {
            address: address.parse().unwrap(),
            secret: Vec::new(),
            certificate: until.to_le_bytes().to_vec(),
            authority: PageAuthority {
                certificate: String::new(),
                until,
            },
        }
    }

    #[test]
    fn a_new_certificate_follows_the_old_one_only_when_that_ends() {
        let here = "100.64.0.1".parse().unwrap();
        let mut kept = Kept::default();
        assert!(kept.needs(here, 0));
        kept.take(one("100.64.0.1", 820 * DAY), here, 0);
        assert!(!kept.needs(here, 759 * DAY));
        let late = 760 * DAY;
        assert!(kept.needs(here, late));
        kept.take(one("100.64.0.1", late + 820 * DAY), here, late);
        assert!(!kept.needs(here, late));
        let ends = |kept: &Kept, now| {
            let usable = kept.usable(here, now).into_iter();
            usable
                .map(|one| one.authority.until / DAY)
                .collect::<Vec<_>>()
        };
        assert_eq!(ends(&kept, late), [820, 1580]);
        assert_eq!(ends(&kept, 821 * DAY), [1580]);
        // If the machine was off for all that time.
        assert!(ends(&kept, 1600 * DAY).is_empty() && kept.needs(here, 1600 * DAY));
    }

    #[test]
    fn another_address_needs_another_certificate() {
        let (old, new) = ("100.64.0.1".parse().unwrap(), "100.64.0.2".parse().unwrap());
        let mut kept = Kept::default();
        kept.take(one("100.64.0.1", 820 * DAY), old, 0);
        assert!(kept.needs(new, 0) && kept.usable(new, 0).is_empty());
        // The address may come back before anybody signed for the new one.
        assert!(!kept.needs(old, 0));
        kept.take(one("100.64.0.2", 820 * DAY), new, 0);
        assert!(!kept.needs(new, 0) && kept.needs(old, 0));
    }
}
