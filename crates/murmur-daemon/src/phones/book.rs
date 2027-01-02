//! What a page asks about passes, answered from the logs that know the devices.

use std::{
    net::IpAddr,
    sync::{Arc, OnceLock, Weak},
};

use murmur_core::Label;
use murmur_engine::{Engine, KnownPass};
use murmur_proto::PhoneId;
use murmur_web::{Book, Found, Given, Ticket};

use super::{PASS_MILLIS, age, logs, names};
use crate::{
    DaemonError,
    hub::{Hub, now},
    page, shared,
};

/// Passes that were used on this machine, by their hash.
const USED: &str = "passes_used";

pub(crate) struct Known(pub(crate) Arc<OnceLock<Weak<Hub>>>);

impl Known {
    fn with<T>(
        &self,
        action: impl FnOnce(&Arc<Hub>) -> Result<T, DaemonError>,
    ) -> Result<T, DaemonError> {
        let hub = self.0.get().and_then(Weak::upgrade);
        action(&hub.ok_or(DaemonError::NoRoom)?)
    }

    /// Looks in one log after the other, until one knows it.
    fn first<T>(
        &self,
        action: impl Fn(&Engine) -> Result<Option<T>, DaemonError>,
    ) -> Result<Option<T>, DaemonError> {
        self.with(|hub| {
            let house = hub.fleet.house().ok_or(DaemonError::NoRoom)?;
            for log in logs(&house, hub) {
                // One at a time, since this holds the engine.
                if let Some(found) = log.with(|active| action(&active.engine))? {
                    return Ok(Some(found));
                }
            }
            Ok(None)
        })
    }
}

fn used(engine: &Engine) -> Result<Vec<[u8; 32]>, DaemonError> {
    let stored = shared::load::<Vec<[u8; 32]>>(engine, USED)?;
    Ok(stored.map_or_else(Vec::new, |(_, used)| used))
}

/// The pass, if it still lets its phone in.
fn good(engine: &Engine, hash: &[u8; 32]) -> Result<Option<KnownPass>, DaemonError> {
    let Some(pass) = engine.find_pass(hash) else {
        return Ok(None);
    };
    // Before 0.9 there were passes for new devices. Those sign in now.
    let is_good = !pass.pairs
        && age(pass.since).is_some_and(|age| age < PASS_MILLIS)
        && engine.is_newest_pass(hash)
        && !used(engine)?.contains(hash);
    Ok(is_good.then_some(pass))
}

impl Book for Known {
    fn redeem(&self, hash: [u8; 32]) -> Result<Option<Ticket>, String> {
        let redeemed = self.first(|engine| {
            let Some(pass) = good(engine, &hash)? else {
                return Ok(None);
            };
            let mut used = used(engine)?;
            // Those that are too old by now need not be remembered.
            used.retain(|hash| {
                let pass = engine.find_pass(hash);
                pass.is_none_or(|pass| age(pass.since).is_none_or(|age| age < PASS_MILLIS))
            });
            used.push(hash);
            // Before the device gets anything for it.
            shared::save_here(engine, USED, &used)?;
            let mut known = engine.phones().into_iter();
            let name = known.find(|(id, _)| *id == pass.phone);
            Ok(Some(Ticket {
                phone: pass.phone,
                name: name.map(|(_, name)| name),
                given: Given {
                    by: pass.by,
                    at: pass.at,
                },
            }))
        });
        redeemed.map_err(|error| error.to_string())
    }

    fn find(&self, beginning: [u8; 16]) -> Option<Found> {
        let found = self.first(|engine| {
            let hash = engine.pass_like(beginning);
            let hash = hash.filter(|hash| engine.find_pass(hash).is_some());
            let found = hash.map(|hash| {
                let is_good = good(engine, &hash)?.is_some();
                Ok::<_, DaemonError>(Found { hash, is_good })
            });
            found.transpose()
        });
        found.ok()?
    }

    fn names(&self) -> Vec<Label> {
        self.with(|hub| Ok(names(hub))).unwrap_or_default()
    }

    fn join(&self, phone: PhoneId, name: &Label) -> Result<(), String> {
        let joined = self
            .with(|hub| hub.update(|engine| engine.set_phone(phone, Some(name.clone()), now())));
        joined.map_err(|error| error.to_string())
    }

    fn signed_in(&self, phone: PhoneId, name: &Label, from: IpAddr) -> Result<(), String> {
        let noted = self.with(|hub| page::signed_in(hub, phone, name, from));
        noted.map_err(|error| error.to_string())
    }
}
