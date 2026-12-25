//! Sends requests to the daemon. With a PIN set, the Human's own actions
//! work only on a connection that was unlocked, so one is kept for them. The
//! PIN itself is never kept: locking means closing that connection.

use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

use murmur_client::{Client, ClientError};
use murmur_proto::{Reply, Request, Secret};
use tokio::{
    sync::Mutex,
    time::{sleep, timeout},
};

use crate::text;

/// The code of the answer to an action that needs the PIN first.
pub const LOCKED: &str = "control.locked";
/// Without input for this long, the window locks itself.
pub const IDLE_MILLIS: u64 = 10 * 60 * 1000;

const CHECK: Duration = Duration::from_secs(15);
const ANSWER: Duration = Duration::from_secs(60);
/// Requests that read or write whole files take longer.
const FILE_ANSWER: Duration = Duration::from_secs(30 * 60);

pub struct Control {
    socket: PathBuf,
    /// Set while unlocked. Requests on it are answered one after the other.
    client: Mutex<Option<Client>>,
    /// The last input, in Unix milliseconds, so that sleep counts as well.
    touched: Arc<AtomicU64>,
}

impl Control {
    pub fn new(socket: PathBuf, touched: Arc<AtomicU64>) -> Self {
        Self {
            socket,
            client: Mutex::new(None),
            touched,
        }
    }

    /// Carries out a request. The second value tells whether the window is
    /// unlocked now, if that changed.
    pub async fn ask(&self, request: &Request) -> (Result<Reply, ClientError>, Option<bool>) {
        match request {
            Request::Unlock { pin } => match self.unlock(pin).await {
                Ok(()) => (Ok(Reply::Done), Some(true)),
                Err(error) => (Err(error), None),
            },
            Request::SetPin { current, new } => {
                self.set_pin(request, current.as_ref(), new.as_ref()).await
            }
            _ if !is_controlled(request) => (send(&self.socket, request).await, None),
            _ => {
                let mut kept = self.client.lock().await;
                let Some(client) = kept.as_mut() else {
                    drop(kept);
                    return (send(&self.socket, request).await, None);
                };
                let result = on(client, request).await;
                if matches!(result, Ok(_) | Err(ClientError::Refused(_))) {
                    return (result, None);
                }
                // The connection is lost or out of step, and its unlocking with it.
                *kept = None;
                (result, Some(false))
            }
        }
    }

    async fn unlock(&self, pin: &Secret) -> Result<(), ClientError> {
        let mut client = connect(&self.socket).await?;
        on(&mut client, &Request::Unlock { pin: pin.clone() }).await?;
        self.touched.store(text::now(), Ordering::Relaxed);
        *self.client.lock().await = Some(client);
        Ok(())
    }

    async fn set_pin(
        &self,
        request: &Request,
        current: Option<&Secret>,
        new: Option<&Secret>,
    ) -> (Result<Reply, ClientError>, Option<bool>) {
        if let Some(current) = current
            && let Err(error) = self.unlock(current).await
        {
            return (Err(error), None);
        }
        let result = match self.client.lock().await.as_mut() {
            Some(client) => on(client, request).await,
            None => send(&self.socket, request).await,
        };
        if result.is_err() {
            let unlocked = self.client.lock().await.is_some();
            return (result, Some(unlocked));
        }
        // Whoever just chose the PIN does not have to type it again.
        let unlocked = match new {
            Some(new) => self.unlock(new).await.is_ok(),
            None => false,
        };
        if !unlocked {
            self.lock().await;
        }
        (result, Some(unlocked))
    }

    pub async fn lock(&self) {
        *self.client.lock().await = None;
    }

    /// Forgets the connection after the daemon has gone. True if there was one.
    pub fn lost(&self) -> bool {
        // A request in progress holds the lock and finds out by itself.
        self.client
            .try_lock()
            .is_ok_and(|mut client| client.take().is_some())
    }

    /// Returns once the window was unlocked and left alone for too long.
    pub async fn idle(&self) {
        loop {
            sleep(CHECK).await;
            if self.is_idle() && self.lost() {
                return;
            }
        }
    }

    fn is_idle(&self) -> bool {
        let touched = self.touched.load(Ordering::Relaxed);
        text::now().saturating_sub(touched) >= IDLE_MILLIS
    }
}

/// Requests that never need the PIN run side by side on their own connections,
/// so that a large file does not hold up anything else.
fn is_controlled(request: &Request) -> bool {
    !matches!(
        request,
        Request::Status
            | Request::History { .. }
            | Request::SaveFile { .. }
            | Request::Preview { .. }
            | Request::Storage
            | Request::Nets
            // Needs the session password instead, and can take a while.
            | Request::ChangeNets { .. }
            | Request::CopyFiles { .. }
    )
}

/// Sends one request on a connection of its own.
pub async fn send(socket: &Path, request: &Request) -> Result<Reply, ClientError> {
    on(&mut connect(socket).await?, request).await
}

pub async fn connect(socket: &Path) -> Result<Client, ClientError> {
    timeout(ANSWER, Client::connect(socket))
        .await
        .map_err(|_| silent(ANSWER))?
}

async fn on(client: &mut Client, request: &Request) -> Result<Reply, ClientError> {
    let limit = match request {
        Request::Send { files, .. } if !files.is_empty() => FILE_ANSWER,
        Request::CopyFiles { .. } | Request::SaveFile { .. } | Request::Preview { .. } => {
            FILE_ANSWER
        }
        _ => ANSWER,
    };
    timeout(limit, client.request(request))
        .await
        .map_err(|_| silent(limit))?
}

fn silent(limit: Duration) -> ClientError {
    ClientError::Io(format!("it did not answer within {} s", limit.as_secs()))
}
