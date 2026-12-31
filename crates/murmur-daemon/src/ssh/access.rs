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
use murmur_proto::{Area, Failure, PinMark, SSH_SECONDS, SshAccess, SshInfo, SshProblem};
use tokio::{task::block_in_place, time::sleep};

use super::{
    authorized,
    server::{self, Expiry, Place},
};
use crate::{
    DaemonError,
    house::House,
    hub::{Hub, lock, now},
    human::{self, Shown},
    shared,
    start::letters,
};

/// Where the SSH server of this machine listens. Not shared.
const PORT: &str = "ssh_port";
const MAX_OPEN: usize = 8;
const DAY: u64 = 24 * 60 * 60;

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

fn port(engine: &Engine) -> Result<Option<u16>, DaemonError> {
    Ok(shared::load::<u16>(engine, PORT)?.map(|(_, port)| port))
}

/// The Human's yes for this machine. `given` is as in `human::allow`.
pub(crate) async fn allow(
    house: &House,
    hub: &Hub,
    shown: Shown<'_>,
    given: Option<PinMark>,
    port: Option<u16>,
) -> Result<(), DaemonError> {
    human::allow(house, hub, Area::Ssh, shown, given).await?;
    if let Some(port) = port {
        hub.with(|active| shared::save_here(&active.engine, PORT, &port))?;
    }
    Ok(())
}

/// Its end, which needs nothing. Open keys end too.
pub(crate) fn forbid(house: &House) -> Result<(), DaemonError> {
    human::forbid(house, Area::Ssh)?;
    let ssh = &house.first().hub.fleet.ssh;
    match ssh.place() {
        Some(place) => ssh.keys.clean(&place.home),
        None => Ok(()),
    }
}

pub(super) async fn info(hub: &Hub) -> Result<SshInfo, DaemonError> {
    let (port, is_open, is_paused) = hub.with(|active| {
        let engine = &active.engine;
        let is_open = human::is_open(engine, Area::Ssh)?;
        Ok::<_, DaemonError>((port(engine)?, is_open, human::is_paused(engine, Area::Ssh)?))
    })?;
    let place = hub.fleet.ssh.place();
    let place = place.ok_or_else(|| SshProblem::Failed("there is no home folder".into()))?;
    let user = server::user().await;
    let user = user.ok_or_else(|| SshProblem::Failed("there is no user name".into()))?;
    let server = server::look(&place, port, &user).await;
    let machine = hub.machine_name(hub.key.id()).ok_or(DaemonError::NoRoom)?;
    Ok(SshInfo {
        machine,
        address: None,
        user,
        port: server.port,
        host_keys: server.host_keys,
        server: server.name,
        system: std::env::consts::OS.into(),
        allowed: is_open || is_paused,
        is_paused,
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
    human::require(hub, Area::Ssh)?;
    if !authorized::is_key(key) {
        return Err(SshProblem::BadKey.into());
    }
    human::decides(hub, Area::Ssh, &shown).await?;
    let place = hub.fleet.ssh.place();
    let place = place.ok_or_else(|| SshProblem::Failed("there is no home folder".into()))?;
    let user = server::user().await;
    let user = user.ok_or_else(|| SshProblem::Failed("there is no user name".into()))?;
    let port = hub.with(|active| port(&active.engine))?;
    let server = server::look(&place, port, &user).await;
    if let Some(problem) = server.problem {
        return Err(problem.into());
    }
    // It may have ended while this looked.
    human::require(hub, Area::Ssh)?;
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
