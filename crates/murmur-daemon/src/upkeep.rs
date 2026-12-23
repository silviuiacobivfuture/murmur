//! Keeps a daemon that runs for months from growing.

use std::{sync::Arc, time::Duration};

use murmur_engine::Retention;
use murmur_proto::{Limits, Storage};

use crate::{
    DaemonError, files,
    hub::{Hub, lock, now},
};

const EVERY: Duration = Duration::from_secs(60 * 60);

/// Cleans up at the start and then every hour.
pub(crate) async fn run(hub: Arc<Hub>) {
    loop {
        if hub.has_session()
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
