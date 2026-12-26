//! The subscriptions, one for each session that a page has shown.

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
    /// Of the session that the daemon chooses. It always runs, so that it
    /// remembers problems from before a page was opened.
    usual: Running,
    /// By the session's ID. Never more than this machine has sessions.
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

    /// The one for the session that a request means.
    pub async fn of(&self, daemon: &Daemon) -> Result<Arc<Hub>, WebError> {
        let usual = &self.usual.hub;
        let Some(session) = &daemon.session else {
            return Ok(usual.clone());
        };
        if usual.session().is_none() {
            // It was subscribed before this machine was in a session.
            let any = Daemon {
                session: None,
                ..daemon.clone()
            };
            usual.note_session(&any.status().await?);
        }
        if usual.session().as_ref() == Some(session) {
            return Ok(usual.clone());
        }
        if let Some(hub) = self.running(session) {
            return Ok(hub);
        }
        // Fails if this machine is not in it.
        daemon.connect().await?;
        if let Some(hub) = self.running(session) {
            return Ok(hub);
        }
        let running = Running::start(Daemon {
            open: None,
            ..daemon.clone()
        });
        let hub = running.hub.clone();
        lock(&self.others).insert(session.clone(), running);
        Ok(hub)
    }

    fn running(&self, session: &str) -> Option<Arc<Hub>> {
        let mut others = lock(&self.others);
        others.retain(|_, running| !running.task.is_finished());
        others.get(session).map(|running| running.hub.clone())
    }
}
