//! The password verifier and the PIN: one value each for the whole room,
//! where the newest change wins on every machine.

use murmur_engine::Engine;
use murmur_pair::PairError;
use murmur_proto::{decode, encode};
use serde::{Serialize, de::DeserializeOwned};

use crate::{DaemonError, hub::Hub, hub::lock, hub::now};

pub(crate) const PASSWORD: &str = "verifier";
pub(crate) const PIN: &str = "pin";
/// How this machine's desktop notifies the Human. Not shared.
pub(crate) const POPUPS: &str = "popups";
/// Whether this machine tries the faster way of sending. Not shared.
pub(crate) const FAST_SENDING: &str = "fast_sending";
/// How much this machine takes in the way of files. Not shared.
pub(crate) const FILE_LIMITS: &str = "file_limits";
/// Whether the guide is hidden, and which steps are skipped. Not shared.
pub(crate) const GUIDE: &str = "guide";

/// Two clocks may differ by this much: a wrong time zone is harmless. A change
/// from further in the future is refused, or it would block all later ones.
pub(crate) const MAX_AHEAD: u64 = 24 * 60 * 60 * 1000;

/// When a value was changed, and the value.
pub(crate) type Stamped<T> = (u64, T);

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Verdict {
    Adopted,
    /// The current value is as new or newer.
    Older,
    /// Either this machine's clock or the other one's is wrong.
    Ahead,
}

/// A damaged value is an error, so that a damaged PIN never counts as no PIN.
pub(crate) fn load<T: DeserializeOwned>(
    engine: &Engine,
    name: &str,
) -> Result<Option<Stamped<T>>, DaemonError> {
    let stored = engine.setting(name)?;
    let value = stored.map(|bytes| decode(&bytes)).transpose();
    Ok(value.map_err(|_| PairError::Internal)?)
}

/// For a setting of this machine alone.
pub(crate) fn save_here<T: Serialize>(
    engine: &Engine,
    name: &str,
    value: &T,
) -> Result<(), DaemonError> {
    save(engine, name, &(now(), value))
}

pub(crate) fn save<T: Serialize>(
    engine: &Engine,
    name: &str,
    value: &Stamped<T>,
) -> Result<(), DaemonError> {
    let bytes = encode(value).map_err(|_| PairError::Internal)?;
    Ok(engine.set_setting(name, &bytes)?)
}

/// Takes a value from another machine if it is newer than the current one.
pub(crate) fn adopt<T: Serialize + DeserializeOwned + Ord>(
    engine: &Engine,
    name: &str,
    new: &Stamped<T>,
    now: u64,
) -> Result<Verdict, DaemonError> {
    let limit = now.saturating_add(MAX_AHEAD);
    if new.0 > limit {
        return Ok(Verdict::Ahead);
    }
    // The value itself decides between changes at the same moment, so that all
    // machines choose the same one.
    let current = load::<T>(engine, name)?.filter(|current| current.0 <= limit);
    if current.is_some_and(|current| current >= *new) {
        return Ok(Verdict::Older);
    }
    save(engine, name, new)?;
    Ok(Verdict::Adopted)
}

/// Changes a value here, so that it wins on every machine. `sure` means that
/// this machine's clock is known to be right.
pub(crate) fn change<T: Serialize + DeserializeOwned>(
    engine: &Engine,
    name: &str,
    value: T,
    sure: bool,
    now: u64,
) -> Result<(), DaemonError> {
    let stamp = match load::<T>(engine, name)? {
        Some((current, _)) if current <= now.saturating_add(MAX_AHEAD) => {
            now.max(current.saturating_add(1))
        }
        // The current stamp is impossible, so other machines ignore it too.
        Some(_) if sure => now,
        Some(_) => return Err(DaemonError::Clock(None)),
        None => now,
    };
    save(engine, name, &(stamp, value))
}

/// Compares this machine's clock with those of connected machines. Fails if
/// none of them agrees, because they would then refuse a change made here.
pub(crate) fn is_clock_sure(hub: &Hub) -> Result<bool, DaemonError> {
    let skews: Vec<_> = {
        let links = lock(&hub.links);
        let known = links
            .iter()
            .filter_map(|(id, link)| Some((*id, link.skew()?)));
        known.collect()
    };
    if skews.iter().any(|(_, skew)| *skew <= MAX_AHEAD) {
        return Ok(true);
    }
    match skews.first() {
        Some((id, _)) => Err(DaemonError::Clock(hub.machine_name(*id))),
        None => hub.with(|active| Ok::<_, DaemonError>(active.engine.machines().len() <= 1)),
    }
}

/// Stores a change made by this machine's user, or fails.
pub(crate) fn change_here<T: Serialize + DeserializeOwned>(
    hub: &Hub,
    name: &str,
    value: T,
) -> Result<(), DaemonError> {
    let sure = is_clock_sure(hub)?;
    hub.update(|engine| change(engine, name, value, sure, now()))
}
