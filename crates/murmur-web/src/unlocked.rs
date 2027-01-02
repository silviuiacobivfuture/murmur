//! Connections on which the PIN of a room was given. The PIN itself is not
//! kept. Each is for one phone and one room.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use murmur_client::{Client, ClientError};
use murmur_core::Label;
use murmur_proto::{Reply, Request, Secret};
use tokio::{
    sync::{Mutex as AsyncMutex, watch},
    time::Instant,
};

use crate::{
    WebError,
    daemon::{Daemon, is_locked},
    phones::Paired,
};

const PATIENCE: Duration = Duration::from_secs(20);
/// As in the window.
const IDLE: Duration = Duration::from_secs(10 * 60);

pub(crate) struct Open {
    /// `None` once it is of no use any more.
    client: AsyncMutex<Option<Client>>,
    used: Mutex<Instant>,
    /// How long it stays open without any use.
    idle: Duration,
    revoked: watch::Receiver<()>,
}

impl Open {
    pub fn new(client: Client, paired: &Paired, idle: Duration) -> Self {
        Self {
            client: AsyncMutex::new(Some(client)),
            used: Mutex::new(Instant::now()),
            idle,
            revoked: paired.revoked.clone(),
        }
    }

    /// Another phone may have the name of a revoked one, but not its access.
    pub fn is_of(&self, paired: &Paired) -> bool {
        self.revoked.same_channel(&paired.revoked)
    }

    pub fn last_used(&self) -> Instant {
        *lock(&self.used)
    }

    pub async fn ask(&self, request: &Request, patience: Duration) -> Result<Reply, WebError> {
        let mut place = self.client.lock().await;
        // Whatever ends this early, the connection is out of step, and its
        // unlocking goes with it.
        let mut client = place.take().ok_or(ClientError::Disconnected)?;
        let result = ask(&mut client, request, patience).await;
        let is_usable = match &result {
            // The PIN was changed elsewhere.
            Err(error) if is_locked(error) => false,
            Err(WebError::Daemon(ClientError::Refused(_))) | Ok(_) => true,
            Err(_) => false,
        };
        if is_usable {
            *place = Some(client);
            *lock(&self.used) = Instant::now();
        }
        result
    }

    pub fn is_open(&self) -> bool {
        let is_idle = lock(&self.used).elapsed() >= self.idle;
        // While it is in use it is open.
        let is_usable = self.client.try_lock().map_or(true, |place| place.is_some());
        is_usable && !is_idle && self.revoked.has_changed().is_ok()
    }
}

/// At most one for each phone and room.
#[derive(Default)]
pub(crate) struct Unlocked(Mutex<HashMap<Key, Arc<Open>>>);

type Key = (Label, Option<String>);

fn key(daemon: &Daemon, paired: &Paired) -> Key {
    (paired.name.clone(), daemon.room.clone())
}

impl Unlocked {
    pub fn find(&self, daemon: &Daemon, paired: &Paired) -> Option<Arc<Open>> {
        self.clean();
        let found = lock(&self.0).get(&key(daemon, paired))?.clone();
        found.is_of(paired).then_some(found)
    }

    pub async fn give(
        &self,
        pin: Secret,
        daemon: &Daemon,
        paired: &Paired,
    ) -> Result<(), WebError> {
        let mut client = connect(daemon).await?;
        ask(&mut client, &Request::Unlock { pin }, PATIENCE).await?;
        let open = Open::new(client, paired, IDLE);
        lock(&self.0).insert(key(daemon, paired), open.into());
        Ok(())
    }

    pub fn forget(&self, daemon: &Daemon, paired: &Paired) {
        lock(&self.0).remove(&key(daemon, paired));
    }

    /// Closes connections that were not used for a while, and those of phones
    /// that were revoked.
    pub fn clean(&self) {
        lock(&self.0).retain(|_, open| open.is_open());
    }
}

/// Before the pass of the page, it only tells that this is the page and opens nothing.
/// Else the daemon would take it for a program that is not logged in.
pub const CLOSED: &str = "closed ";

/// A connection on which nothing is open.
pub(crate) async fn connect(daemon: &Daemon) -> Result<Client, WebError> {
    let client = tokio::time::timeout(PATIENCE, daemon.connect()).await;
    let mut client = client.map_err(|_| WebError::TooSlow)??;
    if let Some(Secret(pass)) = &daemon.pass {
        let pin = Secret(format!("{CLOSED}{pass}"));
        ask(&mut client, &Request::Unlock { pin }, PATIENCE).await?;
    }
    Ok(client)
}

pub(crate) async fn ask(
    client: &mut Client,
    request: &Request,
    patience: Duration,
) -> Result<Reply, WebError> {
    let reply = tokio::time::timeout(patience, client.request(request)).await;
    Ok(reply.map_err(|_| WebError::TooSlow)??)
}

fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}
