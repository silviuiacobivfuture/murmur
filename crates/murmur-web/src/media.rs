//! Sound and video for the viewer. A browser asks for many parts of one file, so its copy
//! stays for a few minutes. Nothing but sound and video is ever sent from here, whatever
//! the file says that it is.

use std::{
    io::{self, SeekFrom},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};

use http_body_util::{BodyExt, channel::Channel};
use hyper::{
    HeaderMap, StatusCode,
    header::{ACCEPT_RANGES, CONTENT_LENGTH, CONTENT_RANGE, HeaderValue, RANGE},
};
use murmur_core::Label;
use murmur_view::{Kind, ViewError};
use tempfile::TempDir;
use tokio::{
    fs::File,
    io::{AsyncReadExt, AsyncSeekExt},
    sync::{OnceCell, Semaphore, watch},
};

use crate::{
    WebError,
    daemon::Daemon,
    download::{Downloads, copy},
    phones::Paired,
    respond::{self, Response, with_body},
    upload::Uploads,
    view::{Place, place},
};

/// A player opens a second part before it closes the first.
const MAX_AT_ONCE: usize = 8;
/// How long a copy stays after its last use.
const LIFETIME: Duration = Duration::from_secs(5 * 60);
const MAX_COPIES: usize = 3;
/// As much as `murmur_view::kind` looks at.
const HEAD: usize = 8 * 1024;

pub(crate) struct Media {
    slots: Arc<Semaphore>,
    copies: Mutex<Vec<Arc<Copy>>>,
}

impl Default for Media {
    fn default() -> Self {
        Self {
            slots: Arc::new(Semaphore::new(MAX_AT_ONCE)),
            copies: Mutex::default(),
        }
    }
}

/// Whose copy it is. A phone whose PIN ran out asks the daemon again.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Owner {
    phone: Label,
    room: Option<String>,
    is_open: bool,
    hash: [u8; 32],
}

struct Copy {
    owner: Owner,
    revoked: watch::Receiver<()>,
    used: Mutex<Instant>,
    file: OnceCell<(TempDir, PathBuf)>,
}

impl Copy {
    fn is_wanted(&self) -> bool {
        let used = *self.used.lock().unwrap_or_else(PoisonError::into_inner);
        used.elapsed() < LIFETIME && self.revoked.has_changed().is_ok()
    }
}

impl Media {
    pub async fn send(
        &self,
        daemon: &Daemon,
        (downloads, uploads): (&Downloads, &Uploads),
        (path, headers): (&str, &HeaderMap),
        mut paired: Paired,
    ) -> Result<Response, WebError> {
        let slot = self.slots.clone().try_acquire_owned();
        let slot = slot.map_err(|_| WebError::Busy)?;
        let (held, path) = match place(path)? {
            Place::Uploaded(id) => {
                let found = uploads.find(&[id], &paired)?.into_iter().next();
                (None, found.ok_or(WebError::UnknownUpload)?)
            }
            Place::Received(hash) => {
                let held = self.copy(daemon, hash, &paired);
                let made = held
                    .file
                    .get_or_try_init(|| downloads.copy_of(daemon, hash));
                let path = made.await?.1.clone();
                (Some(held), path)
            }
        };
        let mut file = File::open(&path).await.map_err(io_error)?;
        let size = file.metadata().await.map_err(io_error)?.len();
        let kind = kind_of(&path, &mut file).await?;
        let asked = headers.get(RANGE).and_then(|range| range.to_str().ok());
        let Ok(part) = asked.map_or(Ok(None), |range| read(range, size)) else {
            return Ok(beyond(size));
        };
        let (from, length) = part.unwrap_or((0, size));
        file.seek(SeekFrom::Start(from)).await.map_err(io_error)?;

        let (sender, body) = Channel::new(2);
        tokio::spawn(async move {
            let _slot = slot;
            tokio::select! {
                () = copy(file.take(length), sender, held) => {}
                _ = paired.revoked.changed() => {}
            }
        });
        let mut response = with_body(kind, body.boxed_unsync());
        let headers = response.headers_mut();
        headers.insert(ACCEPT_RANGES, HeaderValue::from_static("bytes"));
        headers.insert(CONTENT_LENGTH, HeaderValue::from(length));
        if part.is_some() {
            let last = from + length - 1;
            headers.insert(CONTENT_RANGE, range(&format!("{from}-{last}"), size));
            *response.status_mut() = StatusCode::PARTIAL_CONTENT;
        }
        Ok(response)
    }

    /// The copy of this phone, which may have nothing in it yet.
    fn copy(&self, daemon: &Daemon, hash: [u8; 32], paired: &Paired) -> Arc<Copy> {
        self.clean();
        let owner = Owner {
            phone: paired.name.clone(),
            room: daemon.room.clone(),
            is_open: daemon.open.is_some(),
            hash,
        };
        let mut copies = self.copies.lock().unwrap_or_else(PoisonError::into_inner);
        let known = copies.iter().position(|copy| copy.owner == owner);
        let copy = match known {
            Some(place) => copies.remove(place),
            None => Arc::new(Copy {
                owner,
                revoked: paired.revoked.clone(),
                used: Mutex::new(Instant::now()),
                file: OnceCell::new(),
            }),
        };
        *copy.used.lock().unwrap_or_else(PoisonError::into_inner) = Instant::now();
        // The one used last is last. What is played now keeps its copy until it ends.
        copies.push(copy.clone());
        let many = copies.len().saturating_sub(MAX_COPIES);
        copies.drain(..many);
        copy
    }

    /// Deletes what nobody played for a while, and what revoked phones left.
    pub fn clean(&self) {
        let mut copies = self.copies.lock().unwrap_or_else(PoisonError::into_inner);
        copies.retain(|copy| copy.is_wanted());
    }
}

/// The type for the browser, from the bytes of the file.
async fn kind_of(path: &Path, file: &mut File) -> Result<&'static str, WebError> {
    let mut head = Vec::new();
    let start = file.take(HEAD as u64).read_to_end(&mut head).await;
    start.map_err(io_error)?;
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    type_of(&name, &head).ok_or(WebError::View(ViewError::Unreadable))
}

fn type_of(name: &str, head: &[u8]) -> Option<&'static str> {
    let is_video = match murmur_view::kind(name, head) {
        Kind::Sound => false,
        Kind::Video => true,
        _ => return None,
    };
    Some(match (head, is_video) {
        ([0x1a, 0x45, ..], _) => "video/webm",
        ([b'O', b'g', b'g', ..], true) => "video/ogg",
        ([b'O', b'g', b'g', ..], false) => "audio/ogg",
        ([b'f', b'L', ..], _) => "audio/flac",
        ([b'R', b'I', ..], false) => "audio/wav",
        ([b'R', b'I', ..], true) => "video/x-msvideo",
        ([_, _, _, _, b'f', b't', ..], true) => "video/mp4",
        ([_, _, _, _, b'f', b't', ..], false) => "audio/mp4",
        (_, true) => "video/mp4",
        (_, false) => "audio/mpeg",
    })
}

/// Where a part starts and how long it is. `None` stands for the whole file, which is also
/// the answer to what is no range, or to several at once. An error if it has no byte.
fn read(range: &str, size: u64) -> Result<Option<(u64, u64)>, ()> {
    let Some((first, last)) = range
        .strip_prefix("bytes=")
        .and_then(|range| range.trim().split_once('-'))
    else {
        return Ok(None);
    };
    let number = |text: &str| match text.bytes().all(|byte| byte.is_ascii_digit()) {
        true => text.parse::<u64>().ok(),
        false => None,
    };
    let (from, to) = match (first, last) {
        ("", last) => match number(last) {
            None => return Ok(None),
            Some(count) => (
                size.saturating_sub(count),
                if count == 0 { 0 } else { size },
            ),
        },
        (first, last) => match (number(first), last.is_empty(), number(last)) {
            (Some(first), true, _) => (first, size),
            (Some(first), false, Some(last)) if first <= last => {
                (first, last.saturating_add(1).min(size))
            }
            _ => return Ok(None),
        },
    };
    match from < to {
        true => Ok(Some((from, to - from))),
        false => Err(()),
    }
}

fn range(part: &str, size: u64) -> HeaderValue {
    HeaderValue::from_str(&format!("bytes {part}/{size}"))
        .unwrap_or(HeaderValue::from_static("bytes */*"))
}

fn beyond(size: u64) -> Response {
    let mut response = respond::done();
    *response.status_mut() = StatusCode::RANGE_NOT_SATISFIABLE;
    response
        .headers_mut()
        .insert(CONTENT_RANGE, range("*", size));
    response
}

fn io_error(error: io::Error) -> WebError {
    WebError::Io(error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_range_has_bytes_or_says_so() {
        for (range, part) in [
            ("bytes=0-", Ok(Some((0, 100)))),
            ("bytes=0-1", Ok(Some((0, 2)))),
            ("bytes=90-500", Ok(Some((90, 10)))),
            ("bytes=99-99", Ok(Some((99, 1)))),
            ("bytes=-10", Ok(Some((90, 10)))),
            ("bytes=-500", Ok(Some((0, 100)))),
            ("bytes=100-", Err(())),
            ("bytes=-0", Err(())),
            ("bytes=5-2", Ok(None)),
            ("bytes=0-1,5-6", Ok(None)),
            ("bytes=+1-2", Ok(None)),
            ("bytes=-", Ok(None)),
            ("bytes=99999999999999999999-", Ok(None)),
            ("items=0-1", Ok(None)),
            ("", Ok(None)),
        ] {
            assert_eq!(read(range, 100), part, "{range}");
        }
        assert_eq!(read("bytes=0-", 0), Err(()));
    }

    #[test]
    fn only_sound_and_video_have_a_type() {
        for (name, head, kind) in [
            ("a.mp3", &b"ID3\x03rest"[..], Some("audio/mpeg")),
            ("a.wav", b"RIFF....WAVEfmt ", Some("audio/wav")),
            ("a.m4a", b"\0\0\0\x20ftypM4A ", Some("audio/mp4")),
            ("a.mp4", b"\0\0\0\x20ftypisom", Some("video/mp4")),
            ("a.webm", b"\x1a\x45\xdf\xa3", Some("video/webm")),
            ("a.ogg", b"OggS", Some("audio/ogg")),
            ("a.ogv", b"OggS", Some("video/ogg")),
            // The name does not decide.
            ("a.mp4", b"<html><script>", None),
            ("a.mp3", b"<svg onload='x'>", None),
            ("a.wav", b"%PDF-1.7", None),
            ("a.mp3", b"", None),
        ] {
            assert_eq!(type_of(name, head), kind, "{name}");
        }
    }
}
