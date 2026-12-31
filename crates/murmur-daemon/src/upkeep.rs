//! Keeps a daemon that runs for months from growing.

use std::{sync::Arc, time::Duration};

use murmur_engine::{Engine, Retention};
use murmur_net::Sending;
use tokio::task::block_in_place;

use murmur_proto::{FileLimits, Limits, Storage};

use crate::{
    DaemonError, files,
    house::House,
    hub::{Active, Hub, lock, now},
    shared::{self, FAST_SENDING, FILE_LIMITS},
};

const EVERY: Duration = Duration::from_secs(60 * 60);

/// Cleans up at the start and then every hour.
pub(crate) async fn run(hub: Arc<Hub>) {
    loop {
        if hub.is_in_room()
            && let Err(error) = clean(&hub).await
        {
            hub.problem(&error);
        }
        tokio::select! {
            () = tokio::time::sleep(EVERY) => {}
            () = hub.tidy.notified() => {}
        }
    }
}

pub(crate) fn storage(hub: &Hub) -> Result<Storage, DaemonError> {
    let received = block_in_place(|| hub.blobs()?.received().map_err(DaemonError::from))?;
    let files = file_limits(hub)?;
    hub.with(|active| {
        let used = active.engine.storage()?;
        let Retention {
            messages,
            clips,
            bytes,
        } = active.engine.retention();
        Ok::<_, DaemonError>(Storage {
            kept: used.kept,
            bytes: used.bytes,
            disk_free: used.disk_free,
            disk_total: used.disk_total,
            limits: Limits {
                messages,
                clips,
                bytes,
            },
            received,
            files,
        })
    })
}

pub(crate) fn set_limits(hub: &Hub, limits: Limits) -> Result<(), DaemonError> {
    let retention = Retention {
        messages: limits.messages,
        clips: limits.clips,
        bytes: limits.bytes,
    };
    hub.with(|active| active.engine.set_retention(retention, now()))?;
    hub.tidy.notify_one();
    Ok(())
}

pub(crate) fn file_limits(hub: &Hub) -> Result<FileLimits, DaemonError> {
    hub.with(|active| stored_file_limits(&active.engine))
}

pub(crate) fn stored_file_limits(engine: &Engine) -> Result<FileLimits, DaemonError> {
    let stored = shared::load(engine, FILE_LIMITS)?;
    Ok(stored.map(|(_, limits)| limits).unwrap_or_default())
}

fn fast_sending(engine: &Engine) -> bool {
    let stored = shared::load(engine, FAST_SENDING).ok().flatten();
    stored.is_some_and(|(_, fast)| fast)
}

/// All rooms share the port, so each remembers the same choice.
pub(crate) fn is_fast(house: &House) -> bool {
    let is_fast = |active: &mut Active| Ok::<_, DaemonError>(fast_sending(&active.engine));
    let mut rooms = house.rooms().into_iter();
    rooms.any(|room| room.hub.with(is_fast).unwrap_or(false))
}

pub(crate) fn set_fast_sending(house: &House, enabled: bool) -> Result<(), DaemonError> {
    let mut rooms = house.rooms();
    rooms.retain(|room| room.hub.is_in_room());
    if rooms.is_empty() {
        return Err(DaemonError::NoRoom);
    }
    for room in &rooms {
        let save = |active: &mut Active| shared::save_here(&active.engine, FAST_SENDING, &enabled);
        room.hub.with(save)?;
    }
    apply_sending(house)
}

/// Ends all connections, which begin again by themselves.
pub(crate) fn reconnect(house: &House) {
    for room in house.rooms() {
        for link in lock(&room.hub.links).values() {
            link.peer.connection.close(0_u32.into(), b"changed");
        }
        room.hub.changed();
    }
}

/// Makes new connections send the way the Human chose.
pub(crate) fn apply_sending(house: &House) -> Result<(), DaemonError> {
    let sending = if is_fast(house) {
        Sending::Fast
    } else {
        Sending::Careful
    };
    Ok(house.port.set_sending(sending)?)
}

pub(crate) fn set_file_limits(hub: &Arc<Hub>, limits: FileLimits) -> Result<(), DaemonError> {
    hub.with(|active| shared::save_here(&active.engine, FILE_LIMITS, &limits))?;
    hub.blobs()?.set_limits(murmur_store::Limits {
        received: limits.space,
    });
    hub.tidy.notify_one();
    // With higher limits, some that were left out may come now.
    files::fetch_missing(hub);
    Ok(())
}

async fn clean(hub: &Arc<Hub>) -> Result<(), DaemonError> {
    forget_strangers(hub)?;
    // Works in small steps, so messages are not held up.
    files::clean(hub).await
}

/// Drops what is remembered about machines that are not members any more.
fn forget_strangers(hub: &Hub) -> Result<(), DaemonError> {
    let members: Vec<_> = hub.with(|active| {
        let machines = active.engine.machines().into_iter().map(|m| m.0);
        Ok::<_, DaemonError>(machines.chain(active.enrolment.introducer).collect())
    })?;
    lock(&hub.addresses).retain(|id, _| members.contains(id));
    lock(&hub.hints).retain(|id, _| members.contains(id));
    lock(&hub.holds).retain(|id, _| members.contains(id));
    Ok(())
}
