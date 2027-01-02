//! The files with instructions that Claude Code reads at its start.

use std::fs;

use murmur_proto::{ClaudeRefused, MAX_MEMORY, MemoryFile, MemoryInfo};

use super::files::{Places, read, shown, write};

pub(super) fn infos(places: &Places) -> Vec<MemoryInfo> {
    let info = |file| {
        let path = places.memory(file);
        let about = fs::metadata(&path).ok().filter(fs::Metadata::is_file);
        MemoryInfo {
            file,
            path: shown(&path),
            bytes: about.map(|about| about.len()),
        }
    };
    MemoryFile::ALL.into_iter().map(info).collect()
}

fn mark(text: &[u8]) -> String {
    blake3::hash(text).to_hex().as_str()[..16].to_owned()
}

/// Its text, and the mark of it. Both are empty if there is no such file.
pub(super) fn open(
    places: &Places,
    file: MemoryFile,
) -> Result<(String, Option<String>), ClaudeRefused> {
    let path = places.memory(file);
    let Some(bytes) = read(&path, MAX_MEMORY as u64)? else {
        return Ok((String::new(), None));
    };
    let mark = mark(&bytes);
    let text = String::from_utf8(bytes);
    let text = text.map_err(|_| ClaudeRefused::Unreadable(shown(&path)))?;
    Ok((text, Some(mark)))
}

/// Only over the text that the Human saw.
pub(super) fn put(
    places: &Places,
    file: MemoryFile,
    text: &str,
    over: Option<&String>,
) -> Result<(), ClaudeRefused> {
    let path = places.memory(file);
    let (_, held) = open(places, file)?;
    if held.as_ref() != over {
        return Err(ClaudeRefused::Outdated(shown(&path)));
    }
    write(&path, text.as_bytes())
}
