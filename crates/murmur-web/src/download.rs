//! Hands a received file to the phone. The daemon writes a copy to a private
//! folder, which is removed when the download ends.

use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use http_body_util::{
    BodyExt,
    channel::{Channel, Sender},
};
use hyper::{
    body::Bytes,
    header::{CONTENT_DISPOSITION, CONTENT_LENGTH, HeaderValue},
};
use murmur_core::is_hidden;
use murmur_proto::{Reply, Request};
use tempfile::TempDir;
use tokio::{
    fs::File,
    io::{AsyncRead, AsyncReadExt},
    sync::Semaphore,
};

use crate::{
    WebError,
    daemon::{Daemon, unexpected},
    phones::Paired,
    respond::{Response, with_body},
};

const PREFIX: &str = "murmur-download-";
const MAX_AT_ONCE: usize = 4;
const CHUNK: usize = 64 * 1024;
/// Large files take a while to copy.
const COPY_PATIENCE: Duration = Duration::from_secs(5 * 60);
const STALLED: Duration = Duration::from_secs(60);

pub(crate) struct Downloads {
    folder: PathBuf,
    slots: Arc<Semaphore>,
}

impl Downloads {
    /// Removes copies left behind by a crash.
    pub fn open(folder: PathBuf) -> Result<Self, WebError> {
        fs::create_dir_all(&folder).map_err(io_error)?;
        for entry in fs::read_dir(&folder).map_err(io_error)?.flatten() {
            if entry.file_name().to_string_lossy().starts_with(PREFIX) {
                // One that cannot be removed only wastes space.
                let _ = fs::remove_dir_all(entry.path());
            }
        }
        Ok(Self {
            folder,
            slots: Arc::new(Semaphore::new(MAX_AT_ONCE)),
        })
    }

    /// Has the daemon write a file to a private folder. The daemon decides each time
    /// whether this may be read.
    pub async fn copy_of(
        &self,
        daemon: &Daemon,
        hash: [u8; 32],
    ) -> Result<(TempDir, PathBuf), WebError> {
        let private = tempfile::Builder::new()
            .prefix(PREFIX)
            .tempdir_in(&self.folder)
            .map_err(io_error)?;
        let request = Request::SaveFile {
            hash,
            folder: private.path().to_owned(),
            packed: true,
        };
        let path = match daemon.ask_within(&request, COPY_PATIENCE).await? {
            Reply::Saved { path } if path.parent() == Some(private.path()) => path,
            _ => return Err(unexpected()),
        };
        Ok((private, path))
    }

    pub async fn send(
        &self,
        daemon: &Daemon,
        hash: &str,
        mut paired: Paired,
    ) -> Result<Response, WebError> {
        let hash = address(hash)?;
        let slot = self.slots.clone().try_acquire_owned();
        let slot = slot.map_err(|_| WebError::Busy)?;
        let (private, path) = self.copy_of(daemon, hash).await?;
        let file = File::open(&path).await.map_err(io_error)?;
        let size = file.metadata().await.map_err(io_error)?.len();

        let (sender, body) = Channel::new(2);
        tokio::spawn(async move {
            let _slot = slot;
            tokio::select! {
                () = copy(file, sender, private) => {}
                _ = paired.revoked.changed() => {}
            }
        });
        // Never the type the sender claimed: a browser must not open the file
        // as part of this page.
        let mut response = with_body("application/octet-stream", body.boxed_unsync());
        let headers = response.headers_mut();
        headers.insert(CONTENT_LENGTH, HeaderValue::from(size));
        headers.insert(CONTENT_DISPOSITION, disposition(&path));
        Ok(response)
    }
}

/// The hash that a request names.
pub(crate) fn address(hash: &str) -> Result<[u8; 32], WebError> {
    let hash = blake3::Hash::from_hex(hash);
    let hash = hash.map_err(|_| WebError::Invalid("this is not a file's address".into()))?;
    Ok(*hash.as_bytes())
}

/// `_held` is there until the end, such as the folder that the file is in.
///
/// Ending early breaks the promised length, so the browser reports a failure
/// instead of keeping a cut-off file.
pub(crate) async fn copy(
    mut file: impl AsyncRead + Unpin,
    mut sender: Sender<Bytes, io::Error>,
    _held: impl Send,
) {
    loop {
        let mut chunk = vec![0; CHUNK];
        match file.read(&mut chunk).await {
            Ok(0) => return,
            Ok(length) => chunk.truncate(length),
            Err(error) => return sender.abort(error),
        }
        let sent = tokio::time::timeout(STALLED, sender.send_data(chunk.into())).await;
        if !matches!(sent, Ok(Ok(()))) {
            return;
        }
    }
}

/// Percent-encodes the name, so it can hold any character but break nothing.
fn disposition(path: &Path) -> HeaderValue {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy())
        .unwrap_or_default();
    let mut encoded = String::new();
    for c in name.chars().filter(|&c| !is_deceptive(c)) {
        for byte in c.encode_utf8(&mut [0; 4]).bytes() {
            if byte.is_ascii_alphanumeric() || b"-._".contains(&byte) {
                encoded.push(byte.into());
            } else {
                encoded.push_str(&format!("%{byte:02X}"));
            }
        }
    }
    HeaderValue::from_str(&format!("attachment; filename*=UTF-8''{encoded}"))
        .unwrap_or(HeaderValue::from_static("attachment"))
}

/// Control characters, and those that make "exe.jpg" out of "gpj.exe".
fn is_deceptive(c: char) -> bool {
    c.is_control() || is_hidden(c) || matches!(c, '\u{200c}' | '\u{200d}')
}

fn io_error(error: io::Error) -> WebError {
    WebError::Io(error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_names_cannot_break_the_header_or_mislead() {
        let value = disposition(Path::new(
            "/x/a \"b\"\r\nSet-Cookie: é\u{202e}\u{61c}\u{e0041}gpj.exe",
        ));
        assert_eq!(
            value.to_str().unwrap(),
            "attachment; filename*=UTF-8''a%20%22b%22Set-Cookie%3A%20%C3%A9gpj.exe"
        );
    }

    #[test]
    fn only_murmurs_own_leftovers_are_removed() {
        let folder = tempfile::tempdir().unwrap();
        let left = folder.path().join("murmur-download-old");
        let other = folder.path().join("other");
        fs::create_dir(&left).unwrap();
        fs::create_dir(&other).unwrap();
        Downloads::open(folder.path().to_owned()).unwrap();
        assert!(!left.exists() && other.exists());
    }
}
