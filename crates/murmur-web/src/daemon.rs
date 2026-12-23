//! Requests to the daemon, each on its own connection.

use std::{path::PathBuf, time::Duration};

use murmur_client::{Client, ClientError};
use murmur_proto::{Reply, Request, Secret, Status};

use crate::WebError;

const PATIENCE: Duration = Duration::from_secs(20);

pub(crate) struct Daemon {
    pub socket: PathBuf,
    pub pass: Option<Secret>,
}

impl Daemon {
    pub async fn ask(&self, request: &Request) -> Result<Reply, WebError> {
        self.ask_within(request, PATIENCE).await
    }

    pub async fn ask_within(
        &self,
        request: &Request,
        patience: Duration,
    ) -> Result<Reply, WebError> {
        let exchange = async {
            let mut client = Client::connect(&self.socket).await?;
            if let Some(pin) = self.pass.clone() {
                client.request(&Request::Unlock { pin }).await?;
            }
            client.request(request).await
        };
        tokio::time::timeout(patience, exchange)
            .await
            .map_err(|_| WebError::TooSlow)?
            .map_err(WebError::from)
    }

    pub async fn status(&self) -> Result<Status, WebError> {
        match self.ask(&Request::Status).await? {
            Reply::Status(status) => Ok(status),
            _ => Err(unexpected()),
        }
    }
}

/// For a reply of the wrong kind.
pub(crate) fn unexpected() -> WebError {
    WebError::Daemon(ClientError::Malformed)
}
