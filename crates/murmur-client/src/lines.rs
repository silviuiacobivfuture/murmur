//! One JSON value per line. JSON escapes newlines, so they never occur inside a
//! value.

use serde::{Serialize, de::DeserializeOwned};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader};

use crate::ClientError;

/// Bounds memory use. A full page of history with the longest texts fits.
const MAX_LINE: u64 = 64 * 1024 * 1024;

pub struct Lines<S> {
    stream: BufReader<S>,
    buffer: Vec<u8>,
}

impl<S: AsyncRead + AsyncWrite + Unpin> Lines<S> {
    pub fn new(stream: S) -> Self {
        Self {
            stream: BufReader::new(stream),
            buffer: Vec::new(),
        }
    }

    /// Returns `None` when the other side has closed the connection.
    pub async fn read<T: DeserializeOwned>(&mut self) -> Result<Option<T>, ClientError> {
        self.buffer.clear();
        let mut limited = (&mut self.stream).take(MAX_LINE);
        limited
            .read_until(b'\n', &mut self.buffer)
            .await
            .map_err(io)?;
        if self.buffer.is_empty() {
            return Ok(None);
        }
        if self.buffer.last() != Some(&b'\n') {
            return Err(ClientError::Malformed);
        }
        serde_json::from_slice(&self.buffer)
            .map(Some)
            .map_err(|_| ClientError::Malformed)
    }

    pub async fn write<T: Serialize>(&mut self, value: &T) -> Result<(), ClientError> {
        let mut line = serde_json::to_vec(value).map_err(|_| ClientError::Malformed)?;
        line.push(b'\n');
        self.stream.write_all(&line).await.map_err(io)?;
        self.stream.flush().await.map_err(io)
    }
}

fn io(error: std::io::Error) -> ClientError {
    use std::io::ErrorKind::{BrokenPipe, ConnectionReset, NotConnected};
    match error.kind() {
        BrokenPipe | ConnectionReset | NotConnected => ClientError::Disconnected,
        _ => ClientError::Io(error.to_string()),
    }
}
