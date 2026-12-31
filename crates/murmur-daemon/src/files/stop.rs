//! Files that the Human stopped on their way, and those whose rest can be fetched.

use std::{
    collections::{BTreeMap, HashSet},
    sync::{Arc, Mutex},
};

use murmur_proto::{Attachment, Reply};
use murmur_store::Hash;
use tokio::sync::watch;

use super::fetch;
use crate::{
    DaemonError,
    hub::{Hub, lock},
};

/// Of those that stopped before their end.
const MAX_KEPT: usize = 50;

/// Until the daemon ends. Then murmur fetches again what it needs.
pub(crate) struct Stops {
    /// Transfers that shall stop, by their ID.
    asked: watch::Sender<HashSet<u64>>,
    ended: Mutex<BTreeMap<u64, Attachment>>,
    /// Not to be fetched unless the Human wants them.
    unwanted: Mutex<HashSet<Hash>>,
}

impl Default for Stops {
    fn default() -> Self {
        Self {
            asked: watch::Sender::new(HashSet::new()),
            ended: Mutex::default(),
            unwanted: Mutex::default(),
        }
    }
}

impl Stops {
    /// Returns once the Human wants this transfer to stop.
    pub(super) async fn asked(&self, id: u64) {
        let mut asked = self.asked.subscribe();
        if asked.wait_for(|ids| ids.contains(&id)).await.is_err() {
            std::future::pending::<()>().await;
        }
    }

    pub(super) fn keep(&self, id: u64, file: &Attachment, cancelled: bool) {
        if cancelled {
            lock(&self.unwanted).insert(file.hash);
        }
        self.asked.send_modify(|ids| {
            ids.remove(&id);
        });
        let mut ended = lock(&self.ended);
        ended.insert(id, file.clone());
        if ended.len() > MAX_KEPT {
            ended.pop_first();
        }
    }

    pub(super) fn is_unwanted(&self, hash: &Hash) -> bool {
        lock(&self.unwanted).contains(hash)
    }

    pub(super) fn want(&self, hash: &Hash) {
        lock(&self.unwanted).remove(hash);
    }
}

pub(crate) fn cancel(hub: &Hub, id: u64) -> Result<Reply, DaemonError> {
    if !lock(&hub.transfers).contains_key(&id) {
        return Err(DaemonError::TransferOver);
    }
    hub.stops.asked.send_modify(|ids| {
        ids.insert(id);
    });
    Ok(Reply::Done)
}

/// Fetches the rest. Screens see it as a new transfer.
pub(crate) fn again(hub: &Arc<Hub>, id: u64) -> Result<Reply, DaemonError> {
    let file = lock(&hub.stops.ended).remove(&id);
    let file = file.ok_or(DaemonError::TransferOver)?;
    let task_hub = hub.clone();
    hub.spawn(async move {
        match fetch(&task_hub, &file).await {
            Ok(()) | Err(DaemonError::Cancelled) => {}
            Err(error) => {
                // It can be tried once more.
                lock(&task_hub.stops.ended).insert(id, file);
                task_hub.problem(&error);
            }
        }
    });
    Ok(Reply::Done)
}
