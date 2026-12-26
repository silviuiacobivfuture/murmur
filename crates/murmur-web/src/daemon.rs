//! Requests to the daemon, each on its own connection. Every connection says
//! first which session it means.

use std::{path::PathBuf, sync::Arc, time::Duration};

use murmur_client::{Client, ClientError};
use murmur_proto::{Reply, Request, Secret, Status};

use crate::{WebError, unlocked::Open};

const PATIENCE: Duration = Duration::from_secs(20);
/// The daemon's codes for a session that this machine is not in, and for what
/// needs a PIN.
const UNKNOWN: &str = "session.unknown";
const LOCKED: &str = "control.locked";

#[derive(Clone)]
pub(crate) struct Daemon {
    pub socket: PathBuf,
    pub pass: Option<Secret>,
    /// The ID of the session that is meant. Without one it is the usual one.
    pub session: Option<String>,
    /// A connection on which this phone gave the session's PIN.
    pub open: Option<Arc<Open>>,
}

impl Daemon {
    pub async fn connect(&self) -> Result<Client, ClientError> {
        let mut client = Client::connect(&self.socket).await?;
        if let Some(session) = self.session.clone() {
            client.request(&Request::Select { session }).await?;
        }
        Ok(client)
    }

    pub async fn ask(&self, request: &Request) -> Result<Reply, WebError> {
        self.ask_within(request, PATIENCE).await
    }

    pub async fn ask_within(
        &self,
        request: &Request,
        patience: Duration,
    ) -> Result<Reply, WebError> {
        let exchange = async {
            let mut client = self.connect().await?;
            if let Some(pin) = self.pass.clone() {
                client.request(&Request::Unlock { pin }).await?;
            }
            client.request(request).await
        };
        let reply = tokio::time::timeout(patience, exchange)
            .await
            .map_err(|_| WebError::TooSlow)?
            .map_err(WebError::from);
        match (&reply, &self.open) {
            // The page's pass opens only the session that keeps the page. The
            // others ask for their own PIN, as they ask the window.
            (Err(error), Some(open)) if is_locked(error) => open.ask(request, patience).await,
            _ => reply,
        }
    }

    pub async fn status(&self) -> Result<Status, WebError> {
        match self.ask(&Request::Status).await? {
            Reply::Status(status) => Ok(status),
            _ => Err(unexpected()),
        }
    }
}

pub(crate) fn is_locked(error: &WebError) -> bool {
    matches!(error, WebError::Daemon(ClientError::Refused(failure)) if failure.code == LOCKED)
}

/// Whether this machine is not in the session any more.
pub(crate) fn is_gone(error: &ClientError) -> bool {
    matches!(error, ClientError::Refused(failure) if failure.code == UNKNOWN)
}

/// For a reply of the wrong kind.
pub(crate) fn unexpected() -> WebError {
    WebError::Daemon(ClientError::Malformed)
}
