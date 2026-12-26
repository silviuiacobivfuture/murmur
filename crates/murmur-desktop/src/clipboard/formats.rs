//! What programs on Linux call the formats of the clipboard. They are the same
//! on X11 and Wayland.

use std::{path::PathBuf, sync::Arc};

use super::{Clip, Content, uri};
use crate::DesktopError;

/// Set by KeePassXC, KWallet and others on contents they consider secret.
const SECRET_HINT: &str = "x-kde-passwordManagerHint";

const URI_LIST: &str = "text/uri-list";
const GNOME_FILES: &str = "x-special/gnome-copied-files";
const PNG: &str = "image/png";
const FILES: [&str; 2] = [URI_LIST, GNOME_FILES];
/// Best first. `STRING` is Latin-1, the others are read as UTF-8.
const TEXTS: [&str; 5] = [
    "UTF8_STRING",
    "text/plain;charset=utf-8",
    "text/plain;charset=UTF-8",
    "text/plain",
    "STRING",
];

type Get<'a> = &'a dyn Fn(&str) -> Result<Option<Vec<u8>>, DesktopError>;

/// Files if there are any, else text, else an image. `get` returns the contents
/// in one format.
pub(super) fn choose(
    formats: &[String],
    get: impl Fn(&str) -> Result<Option<Vec<u8>>, DesktopError>,
) -> Result<Clip, DesktopError> {
    let sensitive = formats.iter().any(|name| name == SECRET_HINT);
    let offered = |wanted: &[&'static str]| -> Vec<&'static str> {
        let has = |name: &&'static str| formats.iter().any(|format| format == name);
        wanted.iter().copied().filter(has).collect()
    };
    let content = if let Some(files) = files(&get, &offered(&FILES))? {
        Content::Files(files)
    } else if let Some(text) = text(&get, &offered(&TEXTS))? {
        Content::Text(text)
    } else if let Some(png) = image(&get, &offered(&[PNG]))? {
        Content::Image(png)
    } else if formats.is_empty() || !offered(&TEXTS).is_empty() {
        return Err(DesktopError::ClipboardEmpty);
    } else {
        // Upper-case names are X11 internals that would only confuse.
        let mut readable: Vec<_> = formats
            .iter()
            .filter(|name| name.contains('/'))
            .map(|name| crate::text::one_line(name, 60))
            .collect();
        readable.truncate(5);
        return Err(DesktopError::ClipboardUnsupported(readable));
    };
    Ok(Clip { content, sensitive })
}

fn files(get: Get<'_>, formats: &[&str]) -> Result<Option<Vec<PathBuf>>, DesktopError> {
    for format in formats {
        let files = get(format)?.map(|list| uri::decode(&list));
        if let Some(files) = files.filter(|files| !files.is_empty()) {
            return Ok(Some(files));
        }
    }
    Ok(None)
}

fn text(get: Get<'_>, formats: &[&str]) -> Result<Option<String>, DesktopError> {
    for format in formats {
        let Some(bytes) = get(format)?.filter(|bytes| !bytes.is_empty()) else {
            continue;
        };
        return Ok(Some(if *format == "STRING" {
            bytes.into_iter().map(char::from).collect()
        } else {
            String::from_utf8(bytes)
                .unwrap_or_else(|error| String::from_utf8_lossy(error.as_bytes()).into_owned())
        }));
    }
    Ok(None)
}

fn image(get: Get<'_>, formats: &[&str]) -> Result<Option<Vec<u8>>, DesktopError> {
    for format in formats {
        let png = get(format)?;
        if let Some(png) = png.filter(|png| png.starts_with(b"\x89PNG\r\n\x1a\n")) {
            return Ok(Some(png));
        }
    }
    Ok(None)
}

/// Everything to offer for a clip.
pub(super) fn of(clip: Clip) -> Vec<(&'static str, Arc<Vec<u8>>)> {
    let mut formats = match clip.content {
        Content::Text(text) => {
            let text = Arc::new(text.into_bytes());
            ["UTF8_STRING", "text/plain;charset=utf-8", "text/plain"]
                .map(|name| (name, text.clone()))
                .to_vec()
        }
        Content::Image(png) => vec![(PNG, Arc::new(png))],
        Content::Files(files) => {
            let uris: Vec<_> = files.iter().map(|file| uri::encode(file)).collect();
            let list: String = uris.iter().map(|uri| format!("{uri}\r\n")).collect();
            let gnome = format!("copy\n{}", uris.join("\n"));
            vec![
                (URI_LIST, Arc::new(list.into_bytes())),
                (GNOME_FILES, Arc::new(gnome.into_bytes())),
            ]
        }
    };
    if clip.sensitive {
        formats.push((SECRET_HINT, Arc::new(b"secret".to_vec())));
    }
    formats
}
