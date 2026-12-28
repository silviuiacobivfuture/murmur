//! What a page asks about passes, answered from the log of its session.

use std::sync::{Arc, OnceLock, Weak};

use murmur_core::Label;
use murmur_engine::{Engine, KnownPass};
use murmur_proto::PhoneId;
use murmur_web::{Book, Found, Given, Ticket};

use super::{PAIR_MILLIS, PASS_MILLIS, age, names};
use crate::{
    DaemonError,
    guard::stored_pin,
    hub::{Hub, now},
    shared,
};

/// Passes that were used on this machine, by their hash.
const USED: &str = "passes_used";

/// What the page asks about phones, answered from the log of its session.
pub(crate) struct Known(pub(crate) Arc<OnceLock<Weak<Hub>>>);

impl Known {
    fn with<T>(
        &self,
        action: impl FnOnce(&Hub) -> Result<T, DaemonError>,
    ) -> Result<T, DaemonError> {
        let hub = self.0.get().and_then(Weak::upgrade);
        action(&*hub.ok_or(DaemonError::NoSession)?)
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
    let limit = match pass.pairs {
        true => PAIR_MILLIS,
        false => PASS_MILLIS,
    };
    // Another machine made it, see `pair_there`.
    if pass.pairs && stored_pin(engine)?.1.is_none() {
        return Ok(None);
    }
    let is_good = age(pass.since).is_some_and(|age| age < limit)
        && engine.is_newest_pass(hash)
        && !used(engine)?.contains(hash);
    Ok(is_good.then_some(pass))
}

impl Book for Known {
    fn redeem(&self, hash: [u8; 32], pairs: bool) -> Result<Option<Ticket>, String> {
        let redeemed = self.with(|hub| {
            // One at a time, since this holds the engine.
            hub.with(|active| {
                let engine = &active.engine;
                let found = good(engine, &hash)?;
                let Some(pass) = found.filter(|pass| pass.pairs == pairs) else {
                    return Ok(None);
                };
                let mut used = used(engine)?;
                // Those that are too old by now need not be remembered.
                used.retain(|hash| {
                    let pass = engine.find_pass(hash);
                    pass.is_none_or(|pass| age(pass.since).is_none_or(|age| age < PASS_MILLIS))
                });
                used.push(hash);
                // Before the phone gets anything for it.
                shared::save_here(engine, USED, &used)?;
                let mut known = engine.phones().into_iter();
                let name = known
                    .find(|(id, _)| *id == pass.phone)
                    .map(|(_, name)| name);
                Ok::<_, DaemonError>(Some(Ticket {
                    phone: pass.phone,
                    name,
                    given: Given {
                        by: pass.by,
                        at: pass.at,
                    },
                }))
            })
        });
        redeemed.map_err(|error| error.to_string())
    }

    fn find(&self, beginning: [u8; 16]) -> Option<Found> {
        let found = self.with(|hub| {
            hub.with(|active| {
                let engine = &active.engine;
                let hash = engine.pass_like(beginning);
                let hash = hash.filter(|hash| engine.find_pass(hash).is_some());
                let found = hash.map(|hash| {
                    let is_good = good(engine, &hash)?.is_some();
                    Ok::<_, DaemonError>(Found { hash, is_good })
                });
                found.transpose()
            })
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
}
