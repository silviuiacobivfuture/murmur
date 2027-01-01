//! What the viewer shows of a file: its kind, text or rows, and pages as pictures. The
//! file is copied for each request, so that the daemon decides each time who may read it.

use std::{path::PathBuf, time::Duration};

use murmur_view::{MAX_WIDTH, View, ViewError, Viewer};
use tokio::sync::Semaphore;

use crate::{
    WebError,
    daemon::Daemon,
    download::{Downloads, address},
    phones::Paired,
    respond::{self, Response},
    upload::{UploadId, Uploads},
};

/// A phone asks for several pages at once, and each needs a processor for a while.
const MAX_AT_ONCE: usize = 2;
/// How long a request waits for the others.
const PATIENCE: Duration = Duration::from_secs(30);
const USUAL_WIDTH: u32 = 1200;

pub(crate) struct Views {
    slots: Semaphore,
}

impl Default for Views {
    fn default() -> Self {
        Self {
            slots: Semaphore::new(MAX_AT_ONCE),
        }
    }
}

/// What a request names, as in `3f9c…` or `upload/07ab…/page/2`.
#[derive(Debug, PartialEq)]
struct Wanted {
    file: Place,
    page: Option<usize>,
}

#[derive(Debug, PartialEq)]
pub(crate) enum Place {
    /// A file of a message, by its hash.
    Received([u8; 32]),
    /// A file that this phone uploaded, and did not send yet.
    Uploaded(UploadId),
}

fn invalid() -> WebError {
    WebError::Invalid("this is not a file's address".into())
}

fn read(path: &str) -> Result<Wanted, WebError> {
    let (file, page) = match path.split_once("/page/") {
        Some((file, page)) => (file, Some(page.parse().map_err(|_| invalid())?)),
        None => (path, None),
    };
    let file = place(file)?;
    Ok(Wanted { file, page })
}

/// Reads `HASH` or `upload/ID`.
pub(crate) fn place(file: &str) -> Result<Place, WebError> {
    Ok(match file.strip_prefix("upload/") {
        Some(id) => Place::Uploaded(id.to_owned().try_into().map_err(|_| invalid())?),
        None => Place::Received(address(file)?),
    })
}

fn width(query: Option<&str>) -> Result<u32, WebError> {
    let Some(query) = query else {
        return Ok(USUAL_WIDTH);
    };
    let width = query.strip_prefix("width=");
    let width = width.and_then(|width| width.parse().ok());
    width
        .filter(|width| (1..=MAX_WIDTH).contains(width))
        .ok_or_else(|| WebError::Invalid("this is not a width".into()))
}

enum Found {
    View(View),
    Page(Vec<u8>),
}

impl Views {
    pub async fn send(
        &self,
        daemon: &Daemon,
        (downloads, uploads): (&Downloads, &Uploads),
        (path, query): (&str, Option<&str>),
        paired: Paired,
    ) -> Result<Response, WebError> {
        let wanted = read(path)?;
        let width = width(query)?;
        let slot = tokio::time::timeout(PATIENCE, self.slots.acquire()).await;
        let _slot = slot.map_err(|_| WebError::Busy)?;
        let mut revoked = paired.revoked.clone();
        let look = async {
            let (copy, path) = match wanted.file {
                Place::Received(hash) => {
                    let (copy, path) = downloads.copy_of(daemon, hash).await?;
                    (Some(copy), path)
                }
                Place::Uploaded(id) => {
                    let found = uploads.find(&[id], &paired)?;
                    (
                        None,
                        found.into_iter().next().ok_or(WebError::UnknownUpload)?,
                    )
                }
            };
            let looking = tokio::task::spawn_blocking(move || {
                // Deleted only when nobody reads it any more.
                let _copy = copy;
                find(path, wanted.page, width)
            });
            let found = looking.await;
            found
                .map_err(|error| WebError::Io(error.to_string()))?
                .map_err(WebError::View)
        };
        let found = tokio::select! {
            found = look => found?,
            _ = revoked.changed() => return Err(WebError::NotPaired),
        };
        match found {
            Found::View(view) => respond::json(&view),
            Found::Page(picture) => Ok(respond::bytes("image/png", picture)),
        }
    }
}

fn find(path: PathBuf, page: Option<usize>, width: u32) -> Result<Found, ViewError> {
    let viewer = Viewer::own()?;
    Ok(match page {
        Some(number) => Found::Page(viewer.page(&path, number, width)?),
        None => Found::View(viewer.view(&path)?),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_real_addresses_are_read() {
        let hash = "ab".repeat(32);
        let id = "07".repeat(16);
        let received = Place::Received([0xab; 32]);
        let whole = Wanted {
            file: received,
            page: None,
        };
        assert_eq!(read(&hash).unwrap(), whole);
        let page = read(&format!("upload/{id}/page/2")).unwrap();
        assert!(matches!(page.file, Place::Uploaded(_)) && page.page == Some(2));
        for bad in [
            String::new(),
            "../../etc/passwd".into(),
            "upload//etc/passwd".into(),
            format!("upload/{hash}"),
            format!("{hash}/page/"),
            format!("{hash}/page/-1"),
            format!("{hash}/page/1/page/2"),
            format!("{hash}/x"),
        ] {
            assert!(matches!(read(&bad), Err(WebError::Invalid(_))), "{bad}");
        }
    }

    #[test]
    fn a_width_has_limits() {
        assert_eq!(width(None), Ok(USUAL_WIDTH));
        assert_eq!(width(Some("width=360")), Ok(360));
        for bad in ["", "width=", "width=0", "width=4097", "width=9&x=1", "x=1"] {
            assert!(width(Some(bad)).is_err(), "{bad}");
        }
    }
}
