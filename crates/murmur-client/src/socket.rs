//! The local socket. Only the current OS user can open it.

use std::path::PathBuf;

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
        // Private to the user on both systems, unlike /tmp. Where it is not,
        // `connect` and `bind` notice another user.
        let folder = std::env::var_os("XDG_RUNTIME_DIR")
            .or_else(|| std::env::var_os("TMPDIR"))
            .or_else(|| std::env::var_os("HOME"))
            .map_or_else(PathBuf::new, PathBuf::from);
        folder.join("murmur").join("daemon.sock")
    }
}

/// The process at the other end. `None` where that cannot be told, as on Windows.
pub fn process_of(stream: &Stream) -> Option<u32> {
    #[cfg(unix)]
    return stream.peer_cred().ok()?.pid()?.try_into().ok();
    #[cfg(windows)]
    {
        let _ = stream;
        None
    }
}

#[cfg(unix)]
mod unix {
    use std::{
        fs,
        io::ErrorKind,
        os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt},
        path::{Path, PathBuf},
        time::Duration,
    };

    use tokio::net::{UnixListener, UnixStream};

    use super::Stream;
    use crate::ClientError;

    const ROOT: u32 = 0;
    const TRIES: usize = 5;
    const PAUSE: Duration = Duration::from_millis(50);

    /// Nothing was sent yet when the daemon ends a connection this early, for
    /// example because its room is moving, so it is safe to try again.
    pub async fn connect(path: &Path) -> Result<Stream, ClientError> {
        for _ in 0..TRIES {
            match connect_once(path).await {
                Err(ClientError::Disconnected) => tokio::time::sleep(PAUSE).await,
                result => return result,
            }
        }
        Err(ClientError::Disconnected)
    }

    async fn connect_once(path: &Path) -> Result<Stream, ClientError> {
        let stream = UnixStream::connect(path)
            .await
            .map_err(|error| match error.kind() {
                ErrorKind::NotFound | ErrorKind::ConnectionRefused => ClientError::NotRunning,
                // The only invalid thing a path can be here is too long.
                ErrorKind::InvalidInput => ClientError::PathTooLong,
                _ => ClientError::Io(error.to_string()),
            })?;
        check_server(&stream, own_user()?)?;
        Ok(stream)
    }

    /// Clients send passwords and PINs. Where the folder is shared, another
    /// user could listen in the daemon's place.
    fn check_server(stream: &UnixStream, own: u32) -> Result<(), ClientError> {
        let server = stream.peer_cred().map_err(|error| match error.kind() {
            // macOS forgets who it was as soon as the other side closes.
            ErrorKind::NotConnected => ClientError::Disconnected,
            _ => io(&error),
        })?;
        let server = server.uid();
        check_user(server, own, "another user's program listens there")
    }

    /// Whoever owns the folder can replace the socket in it.
    fn check_folder(folder: &Path, own: u32) -> Result<(), ClientError> {
        let owner = fs::metadata(folder).map_err(|e| io(&e))?.uid();
        let why = format!("the folder {} belongs to another user", folder.display());
        check_user(owner, own, &why)
    }

    /// Root can do everything anyway, and may use any user's daemon.
    fn check_user(other: u32, own: u32, why: &str) -> Result<(), ClientError> {
        if other == own || other == ROOT || own == ROOT {
            Ok(())
        } else {
            Err(ClientError::NotYours(why.into()))
        }
    }

    /// A connection to oneself tells the Human without a call into C.
    fn own_user() -> Result<u32, ClientError> {
        let user = || Ok(UnixStream::pair()?.0.peer_cred()?.uid());
        user().map_err(|error: std::io::Error| io(&error))
    }

    fn io(error: &std::io::Error) -> ClientError {
        ClientError::Io(error.to_string())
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
                // A path without a folder has an empty one.
                if !folder.as_os_str().is_empty() {
                    check_folder(folder, own_user()?)?;
                }
            }
            match connect(path).await {
                Ok(_) => return Err(ClientError::Io("another daemon is already running".into())),
                Err(ClientError::NotRunning) if path.exists() => {
                    fs::remove_file(path).map_err(io)?;
                }
                Err(error @ (ClientError::PathTooLong | ClientError::NotYours(_))) => {
                    return Err(error);
                }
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

    #[cfg(test)]
    mod tests {
        #![allow(clippy::unwrap_used)]

        use super::*;

        #[tokio::test]
        async fn only_the_same_user_and_root_are_trusted() {
            let folder = tempfile::tempdir().unwrap();
            let path = folder.path().join("daemon.sock");
            let _listener = Listener::bind(&path).await.unwrap();
            let stream = connect(&path).await.unwrap();
            let own = own_user().unwrap();
            assert_eq!(own, fs::metadata(&path).unwrap().uid());
            assert_eq!(check_server(&stream, own), Ok(()));
            assert_eq!(check_folder(folder.path(), own), Ok(()));
            assert_eq!(check_user(ROOT, 1000, ""), Ok(()));
            assert_eq!(check_user(1000, ROOT, ""), Ok(()));
            // Seen by somebody else, all of this belongs to another user.
            if own != ROOT {
                let is_refused = |result| matches!(result, Err(ClientError::NotYours(_)));
                assert!(is_refused(check_server(&stream, own + 1)));
                assert!(is_refused(check_folder(folder.path(), own + 1)));
            }
        }
    }
}

#[cfg(unix)]
pub use unix::Listener;
#[cfg(unix)]
pub use unix::connect;

#[cfg(windows)]
#[path = "windows.rs"]
mod windows;
#[cfg(windows)]
pub use windows::Listener;
#[cfg(windows)]
pub use windows::connect;
