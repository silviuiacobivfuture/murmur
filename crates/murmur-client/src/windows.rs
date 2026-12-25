//! Windows named pipes. The default pipe security lets other users read, so
//! remote clients are refused and only the first instance may create the name.

use std::{
    io,
    path::{Path, PathBuf},
    pin::Pin,
    task::{Context, Poll},
};

use tokio::{
    io::{AsyncRead, AsyncWrite, ReadBuf},
    net::windows::named_pipe::{ClientOptions, NamedPipeClient, NamedPipeServer, ServerOptions},
};

use crate::{ClientError, owner::is_trusted};

const NOT_FOUND: i32 = 2;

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

pub(crate) async fn connect(path: &Path) -> Result<Stream, ClientError> {
    match ClientOptions::new().open(path) {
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

pub struct Listener {
    next: NamedPipeServer,
    path: PathBuf,
}

impl Listener {
    pub async fn bind(path: &Path) -> Result<Self, ClientError> {
        let next = create(path, true)?;
        Ok(Self {
            next,
            path: path.to_owned(),
        })
    }

    pub async fn accept(&mut self) -> Result<Stream, ClientError> {
        self.next
            .connect()
            .await
            .map_err(|error| ClientError::Io(error.to_string()))?;
        let next = create(&self.path, false)?;
        Ok(Stream::Server(std::mem::replace(&mut self.next, next)))
    }
}

fn create(path: &Path, first: bool) -> Result<NamedPipeServer, ClientError> {
    ServerOptions::new()
        .first_pipe_instance(first)
        .reject_remote_clients(true)
        .create(path)
        .map_err(|error| ClientError::Io(error.to_string()))
}
