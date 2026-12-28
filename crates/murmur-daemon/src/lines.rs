//! The connection of a local client, in words that it knows.

use std::time::Duration;

use murmur_client::{ClientError, Stream};
use murmur_proto::{Codes, Reply};
use serde::de::DeserializeOwned;
use tokio::time::timeout;

/// How long a client may leave a reply unread.
pub(crate) const PATIENCE: Duration = Duration::from_secs(30);

pub(crate) struct Lines {
    lines: murmur_client::Lines<Stream>,
    /// See `Asked`. Until it asked for something, it could be an old one.
    pub(crate) reads: u16,
}

impl Lines {
    pub(crate) fn new(stream: Stream) -> Self {
        Self {
            lines: murmur_client::Lines::new(stream),
            reads: 0,
        }
    }

    pub(crate) async fn read<T: DeserializeOwned>(&mut self) -> Result<Option<T>, ClientError> {
        self.lines.read().await
    }

    /// Sends a reply. A client that stops reading is dropped after a while, so
    /// that it cannot keep its task and its messages forever.
    pub(crate) async fn write(&mut self, reply: &Reply) -> Result<(), ClientError> {
        let codes = Codes::for_client(self.reads);
        let written = match codes {
            Codes::New => timeout(PATIENCE, self.lines.write(reply)).await,
            Codes::Old => {
                let mut reply = reply.clone();
                reply.use_codes(codes);
                timeout(PATIENCE, self.lines.write(&reply)).await
            }
        };
        written.unwrap_or(Err(ClientError::Disconnected))
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    /// Time is simulated here, so nothing really waits.
    #[tokio::test(start_paused = true)]
    async fn a_client_that_never_reads_is_dropped() {
        let (ours, _theirs) = Stream::pair().unwrap();
        let mut lines = Lines::new(ours);
        let reply = Reply::Items { items: Vec::new() };
        let started = tokio::time::Instant::now();
        let mut written = 0;
        while lines.write(&reply).await.is_ok() {
            written += 1;
            assert!(written < 1_000_000);
        }
        assert!(written > 0);
        assert!(started.elapsed() < PATIENCE * 2);
    }
}
