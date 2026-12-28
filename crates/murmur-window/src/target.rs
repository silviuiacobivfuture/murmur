//! Which daemon the window talks to, and which of its sessions is meant.

use std::{path::PathBuf, sync::OnceLock, time::Duration};

use murmur_client::{Client, ClientError};
use murmur_proto::{Reply, Request, Secret, Status};
use tokio::time::timeout;

const ANSWER: Duration = Duration::from_secs(60);
/// Requests that read or write whole files take longer.
const FILE_ANSWER: Duration = Duration::from_secs(30 * 60);
/// The code of the answer when this machine is not in the session any more.
const UNKNOWN: &str = "session.unknown";

/// Every connection says first which session it means, so that nothing the Human
/// does can end up in another one.
pub struct Target {
    socket: PathBuf,
    /// The ID. Empty until the daemon has said which one it shows by itself.
    session: OnceLock<String>,
}

impl Target {
    pub fn new(socket: PathBuf, session: Option<String>) -> Self {
        Self {
            socket,
            session: session.map_or_else(OnceLock::new, OnceLock::from),
        }
    }

    /// Stays with the session that is shown, also if another one becomes the
    /// usual one later.
    pub fn stay(&self, status: &Status) {
        if let Some(shown) = status.sessions.iter().find(|session| session.is_shown) {
            self.session.get_or_init(|| shown.id.clone());
        }
    }

    pub async fn connect(&self) -> Result<Client, ClientError> {
        let mut client = timeout(ANSWER, Client::connect(&self.socket))
            .await
            .map_err(|_| silent(ANSWER))??;
        if let Some(session) = self.session.get() {
            let session = session.clone();
            on(&mut client, &Request::Select { session }).await?;
        }
        Ok(client)
    }

    /// A connection on which the PIN was given.
    pub async fn unlocked(&self, pin: &Secret) -> Result<Client, ClientError> {
        let mut client = self.connect().await?;
        on(&mut client, &Request::Unlock { pin: pin.clone() }).await?;
        Ok(client)
    }

    /// Sends one request on a connection of its own.
    pub async fn send(&self, request: &Request) -> Result<Reply, ClientError> {
        on(&mut self.connect().await?, request).await
    }

    /// Enters another session and returns the state of that one, where the
    /// daemon puts the connection.
    pub async fn enter(&self, request: &Request) -> Result<Reply, ClientError> {
        let mut client = self.connect().await?;
        on(&mut client, request).await?;
        on(&mut client, &Request::Status).await
    }

    /// Whether the session that was chosen is gone.
    pub fn is_gone(error: &ClientError) -> bool {
        matches!(error, ClientError::Refused(failure) if failure.code == UNKNOWN)
    }
}

pub async fn on(client: &mut Client, request: &Request) -> Result<Reply, ClientError> {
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
