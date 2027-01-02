//! Files on their way from the page to the daemon. Each is kept in a private
//! folder of its own until it was sent, and for an hour at most.

use std::{
    fs, io,
    path::PathBuf,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

use aws_lc_rs::digest::{Context, SHA256};
use http_body_util::BodyExt;
use hyper::{HeaderMap, body::Incoming, header::CONTENT_LENGTH};
use murmur_core::Label;
use murmur_proto::{Reply, Request};
use serde::{Deserialize, Serialize};
use tempfile::TempDir;
use tokio::{fs::File, io::AsyncWriteExt, sync::Semaphore, sync::watch, time::Instant};

use crate::{
    WebError,
    codes::random_hex,
    daemon::{Daemon, unexpected},
    phones::Paired,
    respond::{Response, json},
};

const PREFIX: &str = "murmur-upload-";
const GIB: u64 = 1024 * 1024 * 1024;
const MAX_SIZE: u64 = GIB;
/// For all phones together.
const MAX_KEPT: u64 = 2 * GIB;
/// As many as the daemon takes in one message.
const MAX_FILES: usize = 256;
const MAX_AT_ONCE: usize = 4;
/// Must stay free on the disk, beside the upload and the daemon's copy of it.
const SPARE: u64 = GIB;
const STALLED: Duration = Duration::from_secs(60);
const LIFETIME: Duration = Duration::from_secs(60 * 60);
const MAX_NAME: usize = 200;

/// Names an upload. It is random, so one phone cannot guess another's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub(crate) struct UploadId(String);

impl TryFrom<String> for UploadId {
    type Error = &'static str;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        let digit = |b: u8| b.is_ascii_digit() || (b'a'..=b'f').contains(&b);
        match text.len() == 32 && text.bytes().all(digit) {
            true => Ok(Self(text)),
            false => Err("this is not an upload"),
        }
    }
}

impl From<UploadId> for String {
    fn from(id: UploadId) -> Self {
        id.0
    }
}

struct Upload {
    id: UploadId,
    phone: Label,
    /// Closes when the phone is revoked, which ends its uploads too.
    revoked: watch::Receiver<()>,
    path: PathBuf,
    until: Instant,
    /// Deletes the file, then gives its room back.
    _folder: TempDir,
    _taken: Taken,
}

pub(crate) struct Uploads {
    folder: PathBuf,
    slots: Semaphore,
    used: Arc<AtomicU64>,
    kept: Mutex<Vec<Upload>>,
}

/// Bytes set aside until dropped.
struct Taken(Arc<AtomicU64>, u64);

impl Taken {
    fn take(used: &Arc<AtomicU64>, size: u64) -> Option<Self> {
        let fits = |used: u64| used.checked_add(size).filter(|sum| *sum <= MAX_KEPT);
        used.try_update(Ordering::Relaxed, Ordering::Relaxed, fits)
            .ok()?;
        Some(Self(used.clone(), size))
    }
}

impl Drop for Taken {
    fn drop(&mut self) {
        self.0.fetch_sub(self.1, Ordering::Relaxed);
    }
}

impl Uploads {
    /// Removes files left behind by a crash.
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
            slots: Semaphore::new(MAX_AT_ONCE),
            used: Arc::default(),
            kept: Mutex::default(),
        })
    }

    /// Stores the body as a file. Its size must be known from the start, so
    /// that it is refused before anything is written.
    pub async fn receive(
        &self,
        daemon: &Daemon,
        headers: &HeaderMap,
        query: Option<&str>,
        body: Incoming,
        mut paired: Paired,
    ) -> Result<Response, WebError> {
        let name = query
            .and_then(|query| query.strip_prefix("name="))
            .and_then(decode)
            .ok_or_else(|| WebError::Invalid("the file needs a name".into()))?;
        let size = headers
            .get(CONTENT_LENGTH)
            .and_then(|value| value.to_str().ok()?.parse::<u64>().ok())
            .ok_or_else(|| WebError::Invalid("the file's size must be given".into()))?;
        if size > MAX_SIZE {
            return Err(WebError::TooLarge(MAX_SIZE));
        }
        self.clean();
        let mine = |upload: &&Upload| upload.phone == paired.name;
        if self.kept().iter().filter(mine).count() >= MAX_FILES {
            return Err(WebError::Busy);
        }
        let _slot = self.slots.try_acquire().map_err(|_| WebError::Busy)?;
        let taken = Taken::take(&self.used, size).ok_or(WebError::Busy)?;
        match daemon.ask(&Request::Storage).await? {
            Reply::Storage(storage) if storage.disk_free < 2 * size + SPARE => {
                return Err(WebError::NoSpace);
            }
            Reply::Storage(_) => {}
            _ => return Err(unexpected()),
        }
        let private = tempfile::Builder::new()
            .prefix(PREFIX)
            .tempdir_in(&self.folder)
            .map_err(io_error)?;
        let path = private.path().join(safe(&name));
        // Created here and not while receiving: if that is cut off, the file
        // could still appear while its folder is deleted, and both would stay.
        let file = fs::File::create_new(&path).map_err(io_error)?;
        tokio::select! {
            // Nothing is kept that the phone did not sign.
            written = write(file.into(), body, size) => paired.vouch_hash(&written?)?,
            _ = paired.revoked.changed() => return Err(WebError::SignedOut),
        }
        let id = UploadId(random_hex::<16>()?);
        self.kept().push(Upload {
            id: id.clone(),
            phone: paired.name,
            revoked: paired.revoked,
            path,
            until: Instant::now() + LIFETIME,
            _folder: private,
            _taken: taken,
        });
        json(&id)
    }

    /// Where these files are, if all of them are this phone's. They stay until
    /// `finish`, so that a message that was refused can be sent again.
    pub fn find(&self, ids: &[UploadId], paired: &Paired) -> Result<Vec<PathBuf>, WebError> {
        self.clean();
        let mut kept = self.kept();
        let mut find = |id: &UploadId| {
            let mut kept = kept.iter_mut();
            let upload = kept.find(|upload| upload.id == *id && upload.phone == paired.name)?;
            // It must not disappear while the daemon reads it.
            upload.until = Instant::now() + LIFETIME;
            Some(upload.path.clone())
        };
        let paths = ids.iter().map(|id| find(id).ok_or(WebError::UnknownUpload));
        paths.collect()
    }

    /// Deletes files that the daemon has taken.
    pub fn finish(&self, ids: &[UploadId]) {
        self.kept().retain(|upload| !ids.contains(&upload.id));
    }

    /// Deletes what nobody sent in time, and what revoked phones left.
    pub fn clean(&self) {
        let now = Instant::now();
        self.kept()
            .retain(|upload| upload.until > now && upload.revoked.has_changed().is_ok());
    }

    fn kept(&self) -> MutexGuard<'_, Vec<Upload>> {
        self.kept.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

async fn write(mut file: File, mut body: Incoming, size: u64) -> Result<[u8; 32], WebError> {
    let mut written = 0;
    let mut hash = Context::new(&SHA256);
    loop {
        let next = tokio::time::timeout(STALLED, body.frame()).await;
        let Some(frame) = next.map_err(|_| WebError::TooSlow)? else {
            break;
        };
        let frame = frame.map_err(|error| WebError::Invalid(error.to_string()))?;
        if let Ok(data) = frame.into_data() {
            written += data.len() as u64;
            if written > size {
                return Err(WebError::TooLarge(size));
            }
            hash.update(&data);
            file.write_all(&data).await.map_err(io_error)?;
        }
    }
    if written != size {
        return Err(WebError::Invalid("the file did not arrive whole".into()));
    }
    file.flush().await.map_err(io_error)?;
    let mut whole = [0; 32];
    whole.copy_from_slice(hash.finish().as_ref());
    Ok(whole)
}

/// Undoes percent-encoding. `None` if it is not valid.
fn decode(text: &str) -> Option<String> {
    let mut bytes = Vec::new();
    let mut rest = text.bytes();
    while let Some(byte) = rest.next() {
        bytes.push(match byte {
            b'%' => {
                let digits = [rest.next()?, rest.next()?];
                let digits = digits.iter().all(u8::is_ascii_hexdigit).then_some(digits)?;
                u8::from_str_radix(std::str::from_utf8(&digits).ok()?, 16).ok()?
            }
            byte => byte,
        });
    }
    String::from_utf8(bytes).ok()
}

/// A name that is only a name on every system. The daemon passes it on with
/// the file.
fn safe(name: &str) -> String {
    let allowed = |c: char| !c.is_control() && !r#"/\<>:"|?*"#.contains(c);
    let mut safe: String = name
        .chars()
        .map(|c| if allowed(c) { c } else { '_' })
        .collect();
    if safe.len() > MAX_NAME {
        // The ending says what kind of file it is.
        let ending = safe.rsplit_once('.').map(|(_, ending)| ending);
        let ending = ending.filter(|ending| ending.len() <= 16);
        let ending = ending.map_or(String::new(), |ending| format!(".{ending}"));
        safe.truncate(safe.floor_char_boundary(MAX_NAME - ending.len()));
        safe.push_str(&ending);
    }
    let safe = safe.trim().trim_end_matches('.');
    let stem = safe.split('.').next().unwrap_or_default();
    let stem = stem.trim_end().to_ascii_uppercase();
    // Windows takes these for devices, with any ending.
    let numbered = |kind| {
        let number = stem.strip_prefix(kind);
        number.is_some_and(|n| n.len() == 1 && n.as_bytes()[0].is_ascii_digit())
    };
    let device = ["CON", "PRN", "AUX", "NUL"].contains(&stem.as_str());
    match safe {
        "" => "file".into(),
        _ if device || numbered("COM") || numbered("LPT") => format!("_{safe}"),
        _ => safe.into(),
    }
}

fn io_error(error: io::Error) -> WebError {
    WebError::Io(error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_never_lead_out_of_the_folder() {
        for (name, expected) in [
            ("notes.txt", "notes.txt"),
            ("../../etc/passwd", ".._.._etc_passwd"),
            (r"C:\x\y.txt", "C__x_y.txt"),
            ("..", "file"),
            (" . ", "file"),
            ("a\0b\n", "a_b_"),
            ("con.txt", "_con.txt"),
            ("LPT1", "_LPT1"),
            ("company.txt", "company.txt"),
        ] {
            assert_eq!(safe(name), expected, "{name:?}");
        }
        let long = safe(&format!("{}.png", "é".repeat(300)));
        assert!(long.len() <= MAX_NAME && long.ends_with("é.png"));
    }

    #[test]
    fn encoded_names_are_read_strictly() {
        assert_eq!(decode("a%20%C3%A9.txt").as_deref(), Some("a é.txt"));
        for bad in ["%", "%2", "%zz", "%+1", "%ff"] {
            assert_eq!(decode(bad), None, "{bad}");
        }
    }

    #[test]
    fn room_is_limited_and_given_back() {
        let used = Arc::new(AtomicU64::new(0));
        let first = Taken::take(&used, MAX_KEPT - 1).unwrap();
        assert!(Taken::take(&used, 2).is_none());
        assert!(Taken::take(&used, u64::MAX).is_none());
        drop(first);
        assert!(Taken::take(&used, MAX_KEPT).is_some());
        assert_eq!(used.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn only_real_ids_are_accepted() {
        for bad in ["/etc/passwd", "", "AB", &"g".repeat(32)] {
            assert!(UploadId::try_from(bad.to_owned()).is_err(), "{bad}");
        }
    }
}
