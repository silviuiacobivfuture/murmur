//! The files with instructions that Claude Code reads at its start.

use std::fs;

use murmur_proto::{ClaudeRefused, MAX_MEMORY, MemoryFile, MemoryInfo};

use super::files::{Places, read, shown, write};

/// Where it is in the end. A link can lead out of the folder, so the Human sees that.
fn real(places: &Places, file: MemoryFile) -> String {
    let path = places.memory(file);
    shown(&fs::canonicalize(&path).unwrap_or(path))
}

pub(super) fn infos(places: &Places) -> Vec<MemoryInfo> {
    let info = |file| {
        let path = places.memory(file);
        let about = fs::metadata(&path).ok().filter(fs::Metadata::is_file);
        MemoryInfo {
            file,
            path: real(places, file),
            bytes: about.map(|about| about.len()),
        }
    };
    MemoryFile::ALL.into_iter().map(info).collect()
}

fn mark(text: &[u8]) -> String {
    blake3::hash(text).to_hex().as_str()[..16].to_owned()
}

/// Its text, the mark of it, and where it is. Without a mark there is no such file.
pub(super) fn open(
    places: &Places,
    file: MemoryFile,
) -> Result<(String, Option<String>, String), ClaudeRefused> {
    let path = places.memory(file);
    let real = real(places, file);
    let Some(bytes) = read(&path, MAX_MEMORY as u64)? else {
        return Ok((String::new(), None, real));
    };
    let mark = mark(&bytes);
    let text = String::from_utf8(bytes);
    let text = text.map_err(|_| ClaudeRefused::Unreadable(shown(&path)))?;
    Ok((text, Some(mark), real))
}

/// Only over the text that the Human saw. Returns that one.
pub(super) fn check(
    places: &Places,
    file: MemoryFile,
    over: Option<&String>,
) -> Result<String, ClaudeRefused> {
    let (held, mark, path) = open(places, file)?;
    match mark.as_ref() == over {
        true => Ok(held),
        false => Err(ClaudeRefused::Outdated(path)),
    }
}

pub(super) fn put(
    places: &Places,
    file: MemoryFile,
    text: &str,
    over: Option<&String>,
) -> Result<(), ClaudeRefused> {
    let held = check(places, file, over)?;
    // A field on a page has only the short ends of lines. The file keeps its own.
    let text = match held.contains("\r\n") && !text.contains('\r') {
        true => text.replace('\n', "\r\n"),
        false => text.to_owned(),
    };
    write(&places.memory(file), text.as_bytes())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn places(home: &std::path::Path) -> Places {
        let config = home.join(".claude");
        Places::new(home.to_str().unwrap(), config.clone(), config)
    }

    #[test]
    fn only_the_text_that_was_seen_is_replaced() {
        let home = tempfile::tempdir().unwrap();
        let places = places(home.path());
        let file = MemoryFile::Inside;
        put(&places, file, "one", None).unwrap();
        let (text, mark, _) = open(&places, file).unwrap();
        assert_eq!(text, "one");
        fs::write(places.memory(file), "two").unwrap();
        for over in [None, mark.as_ref()] {
            let refused = put(&places, file, "three", over);
            assert!(matches!(refused, Err(ClaudeRefused::Outdated(_))));
        }
        assert_eq!(open(&places, file).unwrap().0, "two");
    }

    #[test]
    fn the_ends_of_lines_stay() {
        let home = tempfile::tempdir().unwrap();
        let places = places(home.path());
        let path = places.memory(MemoryFile::Project);
        fs::write(&path, "a\r\nb\r\n").unwrap();
        let (_, mark, _) = open(&places, MemoryFile::Project).unwrap();
        put(&places, MemoryFile::Project, "a\nc\n", mark.as_ref()).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"a\r\nc\r\n");
    }

    #[test]
    fn what_is_no_text_is_neither_shown_nor_replaced() {
        let home = tempfile::tempdir().unwrap();
        let places = places(home.path());
        fs::write(places.memory(MemoryFile::Local), [0xff, 0xfe]).unwrap();
        let refused = put(&places, MemoryFile::Local, "a", None);
        assert!(matches!(refused, Err(ClaudeRefused::Unreadable(_))));
    }
}
