//! Chats with other people of the room, compiled into the binary, and the way to write to
//! them with files. The page loads the script once somebody else is in the room.

use std::sync::LazyLock;

use murmur_core::Label;
use murmur_proto::{EntryId, PeopleAsk, Reply, Request};
use serde::Deserialize;

use crate::{
    WebError,
    api::{parse, with_files},
    daemon::{Daemon, unexpected},
    phones::Paired,
    respond::{Response, json},
    short::{short_style, without_comments},
    upload::{UploadId, Uploads},
};

/// A module, as the other late ones. Only `start.js` must be last.
pub(crate) const SCRIPT: &str = concat!(
    include_str!("../page/persons/talk.js"),
    include_str!("../page/persons/view.js"),
    include_str!("../page/persons/start.js"),
);
pub(crate) const STYLE: &str = include_str!("../page/persons/persons.css");

pub(crate) static SERVED: LazyLock<String> = LazyLock::new(|| without_comments(SCRIPT));

pub(crate) static SERVED_STYLE: LazyLock<String> = LazyLock::new(|| short_style(STYLE));

/// A message to a person. Its files are uploads of this phone, never paths, or the page
/// could send any file of the computer.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Write {
    to: Label,
    text: String,
    reply_to: Option<EntryId>,
    #[serde(default)]
    files: Vec<UploadId>,
}

pub(crate) async fn write(
    daemon: &Daemon,
    uploads: &Uploads,
    body: &[u8],
    paired: &Paired,
) -> Result<Response, WebError> {
    let write: Write = parse(body)?;
    let files = uploads.find(&write.files, paired)?;
    let request = Request::People(PeopleAsk::Write {
        to: write.to,
        text: write.text,
        files,
        reply_to: write.reply_to,
    });
    match with_files(daemon, uploads, &request, &write.files).await? {
        reply @ Reply::People(_) => json(&reply),
        _ => Err(unexpected()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_stays_small() {
        assert!(SERVED.len() < 40_000, "{} bytes", SERVED.len());
        assert!(SERVED_STYLE.len() < 2_000, "{} bytes", SERVED_STYLE.len());
    }
}
