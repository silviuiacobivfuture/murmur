//! The subscriptions, one for each room that a page has shown.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use tokio::task::JoinHandle;

use crate::{
    WebError,
    daemon::Daemon,
    hub::{Hub, lock},
};

struct Running {
    hub: Arc<Hub>,
    task: JoinHandle<()>,
}

/// Dropping this ends them.
pub(crate) struct Hubs {
    /// Of the room that the daemon chooses. It always runs, so that it
    /// remembers problems from before a page was opened.
    usual: Running,
    /// By the room's ID. Never more than this machine has rooms.
    others: Mutex<HashMap<String, Running>>,
}

impl Running {
    fn start(daemon: Daemon) -> Self {
        let hub = Arc::new(Hub::new());
        let running = hub.clone();
        Self {
            hub,
            task: tokio::spawn(async move { running.run(daemon).await }),
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl Hubs {
    /// Must be called in a tokio runtime.
    pub fn start(daemon: Daemon) -> Self {
        Self {
            usual: Running::start(daemon),
            others: Mutex::default(),
        }
    }

    /// The one for the room that a request means.
    pub async fn of(&self, daemon: &Daemon) -> Result<Arc<Hub>, WebError> {
        let usual = &self.usual.hub;
        let Some(room) = &daemon.room else {
            return Ok(usual.clone());
        };
        if usual.room().is_none() {
            // It was subscribed before this machine was in a room.
            let any = Daemon {
                room: None,
                ..daemon.clone()
            };
            usual.note_room(&any.status().await?);
        }
        if usual.room().as_ref() == Some(room) {
            return Ok(usual.clone());
        }
        if let Some(hub) = self.running(room) {
            return Ok(hub);
        }
        // Fails if this machine is not in it.
        daemon.connect().await?;
        if let Some(hub) = self.running(room) {
            return Ok(hub);
        }
        let running = Running::start(Daemon {
            open: None,
            ..daemon.clone()
        });
        let hub = running.hub.clone();
        lock(&self.others).insert(room.clone(), running);
        Ok(hub)
    }

    fn running(&self, room: &str) -> Option<Arc<Hub>> {
        let mut others = lock(&self.others);
        others.retain(|_, running| !running.task.is_finished());
        others.get(room).map(|running| running.hub.clone())
    }
}
