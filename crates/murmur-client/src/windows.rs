//! Windows named pipes. The default pipe security lets other users read, so
//! remote clients are refused and only the first instance may create the name.

use std::{
    io,
    os::windows::io::AsHandle,
    path::{Path, PathBuf},
    pin::Pin,
    task::{Context, Poll},
    time::{Duration, Instant},
};

use interprocess::os::windows::named_pipe::{PipeStream, pipe_mode::Bytes};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, ReadBuf},
    net::windows::named_pipe::{ClientOptions, NamedPipeClient, NamedPipeServer, ServerOptions},
};

use crate::{ClientError, owner::is_trusted};

const NOT_FOUND: i32 = 2;
const ACCESS_DENIED: i32 = 5;
/// Every instance of the pipe has a client, until the server makes another.
const BUSY: i32 = 231;
const NO_DATA: i32 = 232;

/// How long a client waits for a free instance.
const FREE_WITHIN: Duration = Duration::from_secs(2);
/// How long a daemon waits for the name. It stays taken until the clients of
/// the daemon before have noticed that it is gone.
const NAME_WITHIN: Duration = Duration::from_secs(10);
/// A daemon that keeps a client for this long is running.
const STAYS_FOR: Duration = Duration::from_millis(500);
const PAUSE: Duration = Duration::from_millis(20);

pub enum Stream {
    Client(NamedPipeClient),
    Server(NamedPipeServer),
}

macro_rules! each {
    ($self:ident, $pipe:ident => $call:expr) => {
        match $self.get_mut() {
            Stream::Client($pipe) => $call,
            Stream::Server($pipe) => $call,
        }
    };
}

impl AsyncRead for Stream {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        each!(self, pipe => Pin::new(pipe).poll_read(cx, buffer))
    }
}

impl AsyncWrite for Stream {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        each!(self, pipe => Pin::new(pipe).poll_write(cx, bytes))
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        each!(self, pipe => Pin::new(pipe).poll_flush(cx))
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        each!(self, pipe => Pin::new(pipe).poll_shutdown(cx))
    }
}

pub async fn connect(path: &Path) -> Result<Stream, ClientError> {
    let started = Instant::now();
    let opened = loop {
        match ClientOptions::new().open(path) {
            Err(error) if error.raw_os_error() == Some(BUSY) && started.elapsed() < FREE_WITHIN => {
                tokio::time::sleep(PAUSE).await;
            }
            opened => break opened,
        }
    };
    match opened {
        // Clients send passwords and PINs. The name is free while the daemon is
        // off, and another user of this computer could take it.
        Ok(pipe) => match is_trusted(&pipe) {
            Ok(true) => Ok(Stream::Client(pipe)),
            Ok(false) => Err(ClientError::NotYours(
                "another user's program listens there".into(),
            )),
            Err(error) => Err(ClientError::Io(error.to_string())),
        },
        Err(error) if error.raw_os_error() == Some(NOT_FOUND) => Err(ClientError::NotRunning),
        Err(error) => Err(ClientError::Io(error.to_string())),
    }
}

/// The process of a client.
pub fn process_of(stream: &Stream) -> Option<u32> {
    let Stream::Server(pipe) = stream else {
        return None;
    };
    let pipe = pipe.as_handle().try_clone_to_owned().ok()?;
    let pipe = PipeStream::<Bytes, Bytes>::try_from(pipe).ok()?;
    let process = pipe.client_process_id().ok();
    // Else it would wait until the client has read all, in a thread of its own.
    pipe.evade_limbo();
    process
}

pub struct Listener {
    next: NamedPipeServer,
    path: PathBuf,
}

impl Listener {
    pub async fn bind(path: &Path) -> Result<Self, ClientError> {
        let started = Instant::now();
        let next = loop {
            match create(path, true) {
                Err(error) if error.raw_os_error() == Some(ACCESS_DENIED) => {
                    if let Ok(client) = ClientOptions::new().open(path)
                        && is_served(client).await
                    {
                        let why = "another daemon is already running";
                        return Err(ClientError::Io(why.into()));
                    }
                    if started.elapsed() > NAME_WITHIN {
                        return Err(ClientError::Io(error.to_string()));
                    }
                    tokio::time::sleep(PAUSE).await;
                }
                created => break created.map_err(|error| ClientError::Io(error.to_string()))?,
            }
        };
        Ok(Self {
            next,
            path: path.to_owned(),
        })
    }

    pub async fn accept(&mut self) -> Result<Stream, ClientError> {
        loop {
            let connected = self.next.connect().await;
            let next = create(&self.path, false);
            let next = next.map_err(|error| ClientError::Io(error.to_string()))?;
            let used = std::mem::replace(&mut self.next, next);
            match connected {
                Ok(()) => return Ok(Stream::Server(used)),
                // This client is gone already. Others still come.
                Err(error) if error.raw_os_error() == Some(NO_DATA) => {}
                Err(error) => return Err(ClientError::Io(error.to_string())),
            }
        }
    }
}

/// Whether a daemon keeps this client. For a moment, a pipe also lets clients in
/// while the daemon before is closing it, but then they are sent away.
async fn is_served(mut client: NamedPipeClient) -> bool {
    let answer = tokio::time::timeout(STAYS_FOR, client.read(&mut [0])).await;
    // A daemon says nothing until it is asked.
    answer.is_err()
}

fn create(path: &Path, first: bool) -> io::Result<NamedPipeServer> {
    ServerOptions::new()
        .first_pipe_instance(first)
        .reject_remote_clients(true)
        .create(path)
}

#[cfg(test)]
mod tests {
    use tokio::io::AsyncWriteExt;

    use super::*;

    fn name(of: &str) -> PathBuf {
        format!(r"\\.\pipe\murmur-test-{of}-{}", std::process::id()).into()
    }

    #[tokio::test]
    async fn a_new_daemon_waits_for_the_clients_of_the_one_before() {
        let path = name("restart");
        let mut first = Listener::bind(&path).await.unwrap();
        let client = connect(&path).await.unwrap();
        let served = first.accept().await.unwrap();
        assert!(Listener::bind(&path).await.is_err(), "two daemons at once");
        // That try left a client, which is gone by now.
        drop((first, served));
        let leaves = tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(500)).await;
            drop(client);
        });
        let mut second = Listener::bind(&path).await.unwrap();
        leaves.await.unwrap();
        let _client = connect(&path).await.unwrap();
        second.accept().await.unwrap();
    }

    #[tokio::test]
    async fn the_process_of_a_client_is_known_and_the_connection_stays() {
        let path = name("process");
        let mut listener = Listener::bind(&path).await.unwrap();
        let mut client = connect(&path).await.unwrap();
        let mut served = listener.accept().await.unwrap();
        assert_eq!(process_of(&served), Some(std::process::id()));
        client.write_all(b"x").await.unwrap();
        let mut heard = [0];
        served.read_exact(&mut heard).await.unwrap();
        served.write_all(b"y").await.unwrap();
        client.read_exact(&mut heard).await.unwrap();
        assert_eq!(heard, *b"y");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_daemon_can_start_again_at_once() {
        let path = name("again");
        for round in 0..300 {
            let bound = Listener::bind(&path).await;
            let mut listener = bound.unwrap_or_else(|error| panic!("{round}: {error:?}"));
            // It waits for clients when it ends, as a daemon does.
            let served = tokio::spawn(async move { listener.accept().await.map(drop) });
            tokio::time::sleep(Duration::from_millis(1)).await;
            served.abort();
            let _ = served.await;
        }
    }

    #[tokio::test]
    async fn clients_that_leave_at_once_or_come_together_stop_nobody() {
        let path = name("crowd");
        let mut listener = Listener::bind(&path).await.unwrap();
        drop(connect(&path).await.unwrap());
        let server = tokio::spawn(async move {
            loop {
                let mut stream = listener.accept().await.unwrap();
                tokio::spawn(async move { stream.write_all(b"x").await });
            }
        });
        let ask = |path: PathBuf| async move {
            let mut answer = [0];
            let mut stream = connect(&path).await.unwrap();
            stream.read_exact(&mut answer).await.unwrap();
        };
        let all: Vec<_> = (0..30).map(|_| tokio::spawn(ask(path.clone()))).collect();
        for one in all {
            one.await.unwrap();
        }
        server.abort();
    }
}
