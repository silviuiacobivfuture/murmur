//! What programs on Linux call the formats of the clipboard. They are the same
//! on X11 and Wayland.

use std::{path::PathBuf, sync::Arc};

use super::{Clip, Content, uri};
use crate::DesktopError;

/// Set by KeePassXC, KWallet and others on contents they consider secret.
const SECRET_HINT: &str = "x-kde-passwordManagerHint";

/// CopyQ keeps no copy of what has these, and does not take it over.
pub(super) const UNRECORDED: [(&str, &str); 2] = [
    ("application/x-copyq-owner", "murmur"),
    ("application/x-copyq-hidden", "1"),
];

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

/// Whether a password manager marked it.
pub(super) fn is_secret(formats: &[String]) -> bool {
    formats.iter().any(|name| name == SECRET_HINT)
}

type Get<'a> = &'a dyn Fn(&str) -> Result<Option<Vec<u8>>, DesktopError>;

/// Files if there are any, else text, else an image. `get` returns the contents
/// in one format.
pub(super) fn choose(
    formats: &[String],
    get: impl Fn(&str) -> Result<Option<Vec<u8>>, DesktopError>,
) -> Result<Clip, DesktopError> {
    let sensitive = is_secret(formats);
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

type Offered = Vec<(&'static str, Arc<Vec<u8>>)>;

fn of_text(text: String) -> Offered {
    let text = Arc::new(text.into_bytes());
    ["UTF8_STRING", "text/plain;charset=utf-8", "text/plain"]
        .map(|name| (name, text.clone()))
        .to_vec()
}

fn of_files(files: &[PathBuf]) -> Offered {
    let uris: Vec<_> = files.iter().map(|file| uri::encode(file)).collect();
    let list: String = uris.iter().map(|uri| format!("{uri}\r\n")).collect();
    let gnome = format!("copy\n{}", uris.join("\n"));
    vec![
        (URI_LIST, Arc::new(list.into_bytes())),
        (GNOME_FILES, Arc::new(gnome.into_bytes())),
    ]
}

/// Everything to offer for a clip.
pub(super) fn of(clip: Clip) -> Offered {
    let mut formats = match clip.content {
        Content::Text(text) => of_text(text),
        Content::Image(png) => vec![(PNG, Arc::new(png))],
        Content::Files(files) => of_files(&files),
        Content::Both { text, files } => [of_files(&files), of_text(text)].concat(),
    };
    if clip.sensitive {
        formats.push((SECRET_HINT, Arc::new(b"secret".to_vec())));
    }
    formats
}

#[cfg(test)]
mod tests {
    use super::*;

    const NAMES: &str = "UTF8_STRING text/plain;charset=utf-8 text/plain";

    /// Whatever machine it is from: what programs are offered here, and that a copy of it is
    /// the same again. Files never come with their names as text, since a program could take
    /// those in their place.
    #[test]
    fn each_thing_is_offered_in_the_formats_that_programs_take() {
        let png = b"\x89PNG\r\n\x1a\npixels".to_vec();
        let text = |text: &str| (Content::Text(text.into()), NAMES, text.as_bytes().to_vec());
        let files = |paths: &[&str], list: &str| {
            let content = Content::Files(paths.iter().map(PathBuf::from).collect());
            let names = "text/uri-list x-special/gnome-copied-files";
            (content, names, list.as_bytes().to_vec())
        };
        for (content, names, first) in [
            text("a word"),
            text("one\n  two\n\nthree\n"),
            text("žluťoučký kůň 🐎"),
            (Content::Image(png.clone()), PNG, png),
            files(&["/p/plan.txt"], "file:///p/plan.txt\r\n"),
            files(&["/p/a", "/p/b"], "file:///p/a\r\nfile:///p/b\r\n"),
            files(&["/p/folder"], "file:///p/folder\r\n"),
            files(&["/p/a plan ž.txt"], "file:///p/a%20plan%20%C5%BE.txt\r\n"),
        ] {
            let clip = Clip {
                content,
                sensitive: false,
            };
            let offered = of(clip.clone());
            let formats: Vec<_> = offered.iter().map(|(name, _)| (*name).to_owned()).collect();
            assert_eq!(formats.join(" "), names);
            assert_eq!(*offered[0].1, first, "{clip:?}");
            let get = |wanted: &str| {
                let found = offered.iter().find(|(name, _)| *name == wanted);
                Ok(found.map(|(_, bytes)| bytes.to_vec()))
            };
            assert_eq!(choose(&formats, get).unwrap(), clip);
        }
    }

    #[test]
    fn texts_and_files_are_offered_together() {
        let content = Content::Both {
            text: "a word".into(),
            files: vec!["/p/plan.txt".into()],
        };
        let offered = of(Clip {
            content,
            sensitive: false,
        });
        let bytes = |wanted: &str| {
            let found = offered.iter().find(|(name, _)| *name == wanted);
            String::from_utf8(found.unwrap().1.to_vec()).unwrap()
        };
        assert_eq!(bytes("text/plain"), "a word");
        assert_eq!(bytes(URI_LIST), "file:///p/plan.txt\r\n");
    }

    #[test]
    fn a_file_manager_offers_the_names_as_text_too_and_the_files_count() {
        let formats = ["text/plain", "UTF8_STRING", URI_LIST].map(String::from);
        let get = |name: &str| {
            let bytes: &[u8] = match name {
                URI_LIST => b"file:///p/plan.txt\r\n",
                _ => b"/p/plan.txt",
            };
            Ok(Some(bytes.to_vec()))
        };
        let clip = choose(&formats, get).unwrap();
        assert_eq!(clip.content, Content::Files(vec!["/p/plan.txt".into()]));
    }
}
