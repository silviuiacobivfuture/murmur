//! Small copies of pictures, made by the daemon. The page never shows what
//! another machine sent as it is.

use std::time::Duration;

use base64::{Engine as _, prelude::BASE64_STANDARD};
use murmur_proto::{Reply, Request};

use crate::{
    WebError,
    daemon::{Daemon, unexpected},
    respond::{self, Response},
};

/// The daemon may have to fetch the file first.
const PATIENCE: Duration = Duration::from_secs(60);

/// `wanted` is a hash and the longer side in pixels, as in `3f9c…/144`.
pub(crate) async fn send(daemon: &Daemon, wanted: &str) -> Result<Response, WebError> {
    let invalid = || WebError::Invalid("this is not a picture's address".into());
    let (hash, side) = wanted.split_once('/').ok_or_else(invalid)?;
    let request = Request::Preview {
        hash: *blake3::Hash::from_hex(hash)
            .map_err(|_| invalid())?
            .as_bytes(),
        side: side.parse().map_err(|_| invalid())?,
    };
    let picture = match daemon.ask_within(&request, PATIENCE).await? {
        Reply::Preview { picture } => picture.ok_or(WebError::NotOffered)?,
        _ => return Err(unexpected()),
    };
    let contents = BASE64_STANDARD
        .decode(picture.data)
        .map_err(|_| unexpected())?;
    let kind = if contents.starts_with(b"\x89PNG") {
        "image/png"
    } else {
        "image/jpeg"
    };
    Ok(respond::bytes(kind, contents))
}
