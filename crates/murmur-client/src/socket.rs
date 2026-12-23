//! The local socket. Only the current OS user can open it.

use std::path::{Path, PathBuf};

use crate::ClientError;

#[cfg(unix)]
pub type Stream = tokio::net::UnixStream;

/// Client and server ends of a Windows pipe have different types.
#[cfg(windows)]
pub use windows::Stream;

/// Where the daemon listens. `MURMUR_SOCKET` overrides it.
pub fn default_path() -> PathBuf {
    if let Some(path) = std::env::var_os("MURMUR_SOCKET") {
        return path.into();
    }
    #[cfg(windows)]
    {
        let user = std::env::var("USERNAME").unwrap_or_default();
        PathBuf::from(format!(r"\\.\pipe\murmur-{user}"))
    }
    #[cfg(unix)]
    {
        // Private to the user on both systems, unlike /tmp.
        let folder = std::env::var_os("XDG_RUNTIME_DIR")
            .or_else(|| std::env::var_os("TMPDIR"))
            .or_else(|| std::env::var_os("HOME"))
            .map_or_else(PathBuf::new, PathBuf::from);
        folder.join("murmur").join("daemon.sock")
    }
}

#[cfg(unix)]
mod unix {
    use std::{
        fs,
        io::ErrorKind,
        os::unix::fs::{DirBuilderExt, PermissionsExt},
    };

    use tokio::net::{UnixListener, UnixStream};

    use super::{ClientError, Path, PathBuf, Stream};

    pub(crate) async fn connect(path: &Path) -> Result<Stream, ClientError> {
        UnixStream::connect(path)
            .await
            .map_err(|error| match error.kind() {
                ErrorKind::NotFound | ErrorKind::ConnectionRefused => ClientError::NotRunning,
                // The only invalid thing a path can be here is too long.
                ErrorKind::InvalidInput => ClientError::PathTooLong,
                _ => ClientError::Io(error.to_string()),
            })
    }

    pub struct Listener {
        inner: UnixListener,
        path: PathBuf,
    }

    impl Listener {
        /// Replaces a socket left by a crash, but never one still in use.
        pub async fn bind(path: &Path) -> Result<Self, ClientError> {
            let io =
                |error: std::io::Error| ClientError::Io(format!("{}: {error}", path.display()));
            if let Some(folder) = path.parent() {
                fs::DirBuilder::new()
                    .recursive(true)
                    .mode(0o700)
                    .create(folder)
                    .map_err(io)?;
            }
            match connect(path).await {
                Ok(_) => return Err(ClientError::Io("another daemon is already running".into())),
                Err(ClientError::NotRunning) if path.exists() => {
                    fs::remove_file(path).map_err(io)?;
                }
                Err(ClientError::PathTooLong) => return Err(ClientError::PathTooLong),
                Err(_) => {}
            }
            let inner = UnixListener::bind(path).map_err(io)?;
            fs::set_permissions(path, fs::Permissions::from_mode(0o600)).map_err(io)?;
            Ok(Self {
                inner,
                path: path.to_owned(),
            })
        }

        pub async fn accept(&mut self) -> Result<Stream, ClientError> {
            let (stream, _) = self
                .inner
                .accept()
                .await
                .map_err(|error| ClientError::Io(error.to_string()))?;
            Ok(stream)
        }
    }

    impl Drop for Listener {
        fn drop(&mut self) {
            // A leftover file is harmless: the next daemon replaces it.
            let _ = fs::remove_file(&self.path);
        }
    }
}

#[cfg(unix)]
pub use unix::Listener;
#[cfg(unix)]
pub(crate) use unix::connect;

#[cfg(windows)]
#[path = "windows.rs"]
mod windows;
#[cfg(windows)]
pub use windows::Listener;
#[cfg(windows)]
pub(crate) use windows::connect;
