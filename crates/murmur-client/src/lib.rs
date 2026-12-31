//! Local connection between the murmur daemon and its clients: one JSON value
//! per line, over a Unix socket or a Windows named pipe.

pub mod browser;
mod error;
pub mod instances;
mod lines;
#[cfg(windows)]
mod owner;
pub mod place;
pub mod seen;
mod socket;

use murmur_proto::{Asked, Codes, Reply, Request};

pub use error::ClientError;
pub use lines::Lines;
pub use socket::{Listener, Stream, connect, default_path, process_of};

/// A client's connection to the daemon.
pub struct Client {
    lines: Lines<Stream>,
}

impl Client {
    pub async fn connect(path: &std::path::Path) -> Result<Self, ClientError> {
        let stream = socket::connect(path).await?;
        Ok(Self {
            lines: Lines::new(stream),
        })
    }

    /// Sends a request and waits for its reply. A failure reported by the
    /// daemon is returned as an error. Messages for an agent are confirmed at
    /// once. Whoever passes them on needs `take` instead.
    pub async fn request(&mut self, request: &Request) -> Result<Reply, ClientError> {
        let reply = self.take(request).await?;
        let is_for_agent = matches!(request, Request::Receive { .. } | Request::Wait { .. });
        if is_for_agent && matches!(&reply, Reply::Items { items } if !items.is_empty()) {
            self.received().await;
        }
        Ok(reply)
    }

    /// As `request`, but messages for an agent stay unconfirmed. Unless
    /// `received` follows, the daemon hands them out again when this ends.
    pub async fn take(&mut self, request: &Request) -> Result<Reply, ClientError> {
        self.lines.write(&Asked::new(request)).await?;
        self.next().await
    }

    /// Says that the messages from `take` are where they belong.
    pub async fn received(&mut self) {
        // If this fails, they come once more, which is better than never.
        let _ = self.lines.write(&Asked::new(Request::Received)).await;
    }

    /// Waits for the next reply after `Request::Subscribe`. The daemon may be
    /// older than this program and use the old error codes.
    pub async fn next(&mut self) -> Result<Reply, ClientError> {
        let mut reply: Option<Reply> = self.lines.read().await?;
        if let Some(reply) = &mut reply {
            reply.use_codes(Codes::New);
        }
        match reply {
            Some(Reply::Failed(failure)) => Err(ClientError::Refused(failure)),
            Some(reply) => Ok(reply),
            None => Err(ClientError::Disconnected),
        }
    }
}
