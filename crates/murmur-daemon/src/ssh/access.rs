//! Lets a new connection into this machine: the Human's yes for the machine, and the
//! key of one connection.

use std::{
    collections::BTreeSet,
    net::IpAddr,
    path::Path,
    sync::{Arc, Mutex},
    time::Duration,
};

use murmur_engine::Engine;
use murmur_proto::{Failure, SSH_SECONDS, Secret, SshAccess, SshInfo, SshProblem};
use serde::{Deserialize, Serialize};
use tokio::{task::block_in_place, time::sleep};

use super::{
    authorized,
    proof::{self, Shown},
    server::{self, Expiry, Place},
};
use crate::{
    DaemonError,
    guard::StoredPin,
    hub::{Hub, lock, now},
    shared,
    start::letters,
};

/// The setting of this machine for a room. Not shared, so no other machine can write
/// it.
const ALLOWED: &str = "ssh_allowed";
const MAX_OPEN: usize = 8;
const DAY: u64 = 24 * 60 * 60;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(super) struct Allowed {
    is_allowed: bool,
    port: Option<u16>,
    /// How the Human showed it then, see `proof::mark`.
    mark: StoredPin,
}

/// Keys that are in the file now.
#[derive(Default)]
pub(super) struct Keys {
    open: Mutex<BTreeSet<String>>,
    /// Held while the file changes.
    file: Mutex<()>,
}

impl Keys {
    fn remove(&self, home: &Path, id: &str) -> Result<(), DaemonError> {
        let _file = lock(&self.file);
        if lock(&self.open).remove(id) {
            block_in_place(|| authorized::remove(home, |one| one == id))?;
        }
        Ok(())
    }

    /// All of them, also those from before a crash.
    pub(super) fn clean(&self, home: &Path) -> Result<(), DaemonError> {
        let _file = lock(&self.file);
        lock(&self.open).clear();
        authorized::clean(home)
    }
}

fn allowed(engine: &Engine) -> Result<Allowed, DaemonError> {
    let stored = shared::load::<Allowed>(engine, ALLOWED)?;
    Ok(stored.unwrap_or_default().1)
}

/// Fails unless the Human said yes for this machine, and nobody changed since then how
/// they show that it is them.
pub(super) fn require(hub: &Hub) -> Result<Allowed, DaemonError> {
    let kept = hub.with(|active| allowed(&active.engine))?;
    let name = || hub.machine_name(hub.key.id());
    let name = || name().map_or_else(String::new, |name| name.to_string());
    if !kept.is_allowed {
        return Err(SshProblem::NotAllowed(name()).into());
    }
    if kept.mark != proof::mark(hub)? {
        return Err(SshProblem::Paused(name()).into());
    }
    Ok(kept)
}

/// The Human's yes for this machine, or its end. The end needs nothing.
pub(super) async fn allow(
    hub: &Hub,
    is_allowed: bool,
    port: Option<u16>,
    before: Option<Secret>,
    shown: Option<Shown<'_>>,
) -> Result<(), DaemonError> {
    let mut kept = hub.with(|active| allowed(&active.engine))?;
    if is_allowed {
        let shown = shown.ok_or(DaemonError::Locked)?;
        let is_here = matches!(shown, Shown::Here(_));
        proof::check(hub, shown).await?;
        let mark = proof::mark(hub)?;
        let is_new = kept.mark.1.is_some() && kept.mark != mark;
        // Whoever took another machine could have set a new PIN from there.
        if is_new && !is_here && !proof::knew(hub, kept.mark, before).await? {
            let name = hub.machine_name(hub.key.id());
            let name = name.map_or_else(String::new, |name| name.to_string());
            return Err(SshProblem::Paused(name).into());
        }
        kept.mark = mark;
        kept.port = port.or(kept.port);
    }
    kept.is_allowed = is_allowed;
    hub.with(|active| shared::save_here(&active.engine, ALLOWED, &kept))?;
    if !is_allowed && let Some(place) = hub.fleet.ssh.place() {
        hub.fleet.ssh.keys.clean(&place.home)?;
    }
    hub.changed();
    Ok(())
}

pub(super) async fn info(hub: &Hub) -> Result<SshInfo, DaemonError> {
    let kept = hub.with(|active| allowed(&active.engine))?;
    let place = hub.fleet.ssh.place();
    let place = place.ok_or_else(|| SshProblem::Failed("there is no home folder".into()))?;
    let user = server::user().await;
    let user = user.ok_or_else(|| SshProblem::Failed("there is no user name".into()))?;
    let server = server::look(&place, kept.port, &user).await;
    let machine = hub.machine_name(hub.key.id()).ok_or(DaemonError::NoRoom)?;
    Ok(SshInfo {
        machine,
        address: None,
        user,
        port: server.port,
        host_keys: server.host_keys,
        server: server.name,
        system: std::env::consts::OS.into(),
        allowed: kept.is_allowed,
        is_paused: kept.is_allowed && kept.mark != proof::mark(hub)?,
        problem: server.problem.as_ref().map(Failure::from),
    })
}

/// Lets one connection from `from` in, for a short time.
pub(super) async fn connect(
    hub: &Hub,
    key: &str,
    from: IpAddr,
    shown: Shown<'_>,
) -> Result<SshAccess, DaemonError> {
    let kept = require(hub)?;
    if !authorized::is_key(key) {
        return Err(SshProblem::BadKey.into());
    }
    proof::check(hub, shown).await?;
    let place = hub.fleet.ssh.place();
    let place = place.ok_or_else(|| SshProblem::Failed("there is no home folder".into()))?;
    let user = server::user().await;
    let user = user.ok_or_else(|| SshProblem::Failed("there is no user name".into()))?;
    let server = server::look(&place, kept.port, &user).await;
    if let Some(problem) = server.problem {
        return Err(problem.into());
    }
    // It may have ended while this looked.
    require(hub)?;
    let until = until(
        server::expiry(&server.name.unwrap_or_default()),
        now() / 1000,
    );
    let id = letters::<16>()?;
    let line = authorized::line(key, from.to_canonical(), until.as_deref(), &id);
    let keys = &hub.fleet.ssh.keys;
    {
        let _file = lock(&keys.file);
        if lock(&keys.open).len() >= MAX_OPEN {
            return Err(SshProblem::Busy.into());
        }
        // Before it is there, so that it goes in any case.
        lock(&keys.open).insert(id.clone());
        block_in_place(|| authorized::add(&place.home, &line)).inspect_err(|_| {
            lock(&keys.open).remove(&id);
        })?;
    }
    end_later(hub.fleet.ssh.keys.clone(), place, id.clone());
    Ok(SshAccess {
        id,
        address: from,
        user,
        port: server.port,
        host_keys: server.host_keys,
        seconds: SSH_SECONDS,
    })
}

/// By the clock that nobody can set. What the server does by its own clock comes on
/// top of that.
fn end_later(keys: Arc<Keys>, place: Place, id: String) {
    tokio::spawn(async move {
        sleep(Duration::from_secs(SSH_SECONDS.into())).await;
        // Fails if the file is managed by now. The key is gone in any case.
        let _ = keys.remove(&place.home, &id);
    });
}

pub(super) fn close(hub: &Hub, id: &str) -> Result<(), DaemonError> {
    match hub.fleet.ssh.place() {
        Some(place) => hub.fleet.ssh.keys.remove(&place.home, id),
        None => Ok(()),
    }
}

/// What `expiry-time` takes. A day is by the local time there, so it has some room.
fn until(expiry: Expiry, seconds: u64) -> Option<String> {
    let at = match expiry {
        Expiry::None => return None,
        Expiry::Day => seconds + 2 * DAY,
        Expiry::Moment => seconds + u64::from(SSH_SECONDS),
    };
    let (year, month, day) = date(at / DAY);
    let day = format!("{year:04}{month:02}{day:02}");
    let rest = at % DAY;
    Some(match expiry {
        Expiry::Moment => {
            format!(
                "{day}{:02}{:02}{:02}Z",
                rest / 3600,
                rest / 60 % 60,
                rest % 60
            )
        }
        _ => day,
    })
}

/// The date so many days after 1 January 1970.
fn date(days: u64) -> (u64, u64, u64) {
    // Years begin in March here, so that a leap day is the last one.
    let days = days + 719_468;
    let (era, day) = (days / 146_097, days % 146_097);
    let year = (day - day / 1460 + day / 36_524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    let month = (5 * day + 2) / 153;
    let first = (153 * month + 2) / 5;
    let (month, turn) = if month < 10 {
        (month + 3, 0)
    } else {
        (month - 9, 1)
    };
    (era * 400 + year + turn, month, day - first + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_are_as_the_server_reads_them() {
        let moment = |seconds| until(Expiry::Moment, seconds).unwrap();
        assert_eq!(moment(0), "19700101000100Z");
        assert_eq!(moment(951_782_400 - 60), "20000229000000Z");
        assert_eq!(moment(1_798_761_599), "20270101000059Z");
        assert_eq!(until(Expiry::Day, 1_798_761_599).unwrap(), "20270102");
        assert_eq!(until(Expiry::None, 5), None);
    }
}
