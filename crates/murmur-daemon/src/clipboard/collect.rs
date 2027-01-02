//! Collecting: several texts and files, copied one after the other on any machine, which one
//! paste gives together.

use std::{path::PathBuf, sync::Arc};

use murmur_engine::{EngineError, MAX_FILES, MAX_TEXT};
use murmur_proto::{Attachment, ClipAsk, Event, Reply};
use murmur_store::Blobs;
use tokio::task::block_in_place;

use super::{
    ClipboardError, newest,
    share::{carry, everywhere, places},
};
use crate::{
    DaemonError, files,
    house::{House, Room},
    hub::{lock, now},
};

/// Between two texts: an empty line.
const BETWEEN: &str = "\n\n";
/// Longer first lines are cut in the name of a text.
const TITLE: usize = 60;

/// What is added to the collection.
pub(crate) enum New {
    Files(Vec<PathBuf>),
    Text(String),
}

/// What was copied last, and the room that has it.
struct Before {
    room: Arc<Room>,
    files: Vec<Attachment>,
    /// It was a plain copy of a text.
    text: Option<String>,
}

fn before(house: &House, current: &Arc<Room>) -> Result<Before, DaemonError> {
    let (room, files, text) = match newest(house)? {
        Some((room, item)) => match item.event {
            Event::ClipFiles(files) => (room, files, None),
            Event::ClipText(text) => (room, Vec::new(), Some(text)),
            _ => (current.clone(), Vec::new(), None),
        },
        None => (current.clone(), Vec::new(), None),
    };
    Ok(Before { room, files, text })
}

pub(crate) async fn answer(
    house: &House,
    current: &Arc<Room>,
    ask: ClipAsk,
) -> Result<Reply, DaemonError> {
    match ask {
        ClipAsk::AddText { text } => return add(house, current, New::Text(text)).await,
        ClipAsk::Remove { hash } => remove(house, current, &hash).await?,
        ClipAsk::Clear => {
            let before = before(house, current)?;
            if before.files.is_empty() && before.text.is_none() {
                return Ok(Reply::Done);
            }
            replace(house, &before.room, &[]).await?;
        }
    }
    Ok(Reply::Done)
}

/// The same parts in all rooms that share the clipboard.
async fn replace(
    house: &House,
    source: &Arc<Room>,
    parts: &[Attachment],
) -> Result<(), DaemonError> {
    let share = async |room: Arc<Room>| {
        for part in parts {
            carry(source, &room, part).await?;
        }
        let parts = parts.to_vec();
        let copied = room.hub.update(|engine| engine.copy_files(parts, now()));
        copied.map(|_| ())
    };
    everywhere(places(house, source), share).await
}

async fn remove(house: &House, current: &Arc<Room>, hash: &[u8; 32]) -> Result<(), DaemonError> {
    let before = before(house, current)?;
    let mut parts = before.files;
    let count = parts.len();
    parts.retain(|part| part.hash != *hash);
    if parts.len() == count {
        return Err(ClipboardError::NoPart.into());
    }
    replace(house, &before.room, &parts).await
}

/// Copies something together with what was copied last, on whichever machine that was.
pub(crate) async fn add(
    house: &House,
    current: &Arc<Room>,
    new: New,
) -> Result<Reply, DaemonError> {
    let mut before = before(house, current)?;
    // Whoever adds without a new copy has the whole collection on the clipboard.
    let is_known = match &new {
        New::Text(text) => match &before.text {
            Some(known) => known == text,
            None => match texts(&before.room, &before.files).await {
                Ok(known) => !known.is_empty() && joined(&known) == *text,
                // Its machine is away. Then it cannot be told.
                Err(_) => false,
            },
        },
        New::Files(_) => false,
    };
    if is_known {
        return Ok(added(&before.files, before.text.is_some()));
    }
    check(&before, &new)?;
    let source = before.room.clone();
    let first = before.text.take();
    let all = std::sync::Mutex::new(Vec::new());
    let share = async |room: Arc<Room>| {
        let blobs = room.hub.blobs()?;
        let mut parts = match &first {
            Some(text) => vec![block_in_place(|| part(&blobs, text))?],
            None => Vec::new(),
        };
        for file in &before.files {
            carry(&source, &room, file).await?;
            parts.push(file.clone());
        }
        let known = parts.len();
        let more = match &new {
            New::Files(files) => files::import(&blobs, files)?,
            New::Text(text) => vec![block_in_place(|| part(&blobs, text))?],
        };
        for one in more {
            // Adding the same thing twice changes nothing.
            if !parts
                .iter()
                .any(|part| part.hash == one.hash && part.name == one.name)
            {
                parts.push(one);
            }
        }
        lock(&all).clone_from(&parts);
        if parts.len() == known && Arc::ptr_eq(&room, &source) {
            return Ok(());
        }
        let copied = room.hub.update(|engine| engine.copy_files(parts, now()));
        copied.map(|_| ())
    };
    everywhere(places(house, &source), share).await?;
    let reply = added(&lock(&all), false);
    Ok(reply)
}

fn added(parts: &[Attachment], is_text: bool) -> Reply {
    let texts = parts.iter().filter(|part| part.is_text()).count();
    Reply::Added {
        files: parts.len() - texts,
        texts: texts + usize::from(is_text),
    }
}

/// One paste has to be able to give all of it.
fn check(before: &Before, new: &New) -> Result<(), EngineError> {
    let (count, size) = match new {
        New::Files(files) => (files.len(), 0),
        New::Text(text) => (1, text.len()),
    };
    let count = before.files.len() + usize::from(before.text.is_some()) + count;
    if count > MAX_FILES {
        return Err(EngineError::TooManyFiles(count));
    }
    let known = before.files.iter().filter(|part| part.is_text());
    let known: u64 = known.map(|part| part.size).sum();
    let known = usize::try_from(known).unwrap_or(usize::MAX);
    let first = before.text.as_ref().map_or(0, String::len);
    let size = known.saturating_add(first).saturating_add(size);
    match size > MAX_TEXT {
        true => Err(EngineError::TextTooLong(size)),
        false => Ok(()),
    }
}

/// Keeps a text as one part.
fn part(blobs: &Blobs, text: &str) -> Result<Attachment, DaemonError> {
    let (hash, size) = blobs.import(text.as_bytes())?;
    Ok(Attachment {
        hash,
        size,
        name: title(text) + ".txt",
        media_type: Attachment::TEXT.into(),
    })
}

/// Its first line that is not empty, as a file can be called.
fn title(text: &str) -> String {
    let line = text.lines().map(str::trim).find(|line| !line.is_empty());
    let line = line
        .unwrap_or_default()
        .trim_start_matches(['.', '/', '\\'])
        .chars();
    let plain = line.map(
        |one| match one.is_control() || r#"/\:*?"<>|"#.contains(one) {
            true => ' ',
            false => one,
        },
    );
    let name: String = plain.take(TITLE).collect();
    match name.trim() {
        "" => "text".into(),
        name => name.into(),
    }
}

/// The texts among the parts, in their order. They never become files on this machine.
pub(super) async fn texts(
    room: &Arc<Room>,
    parts: &[Attachment],
) -> Result<Vec<String>, DaemonError> {
    let mut texts = Vec::new();
    // Another machine chose the size.
    let mut left = MAX_TEXT as u64;
    for part in parts.iter().filter(|part| part.is_text()) {
        left = left
            .checked_sub(part.size)
            .ok_or(EngineError::TextTooLong(MAX_TEXT + 1))?;
        files::fetch(&room.hub, part).await?;
        let blobs = room.hub.blobs()?;
        let bytes = block_in_place(|| {
            let mut reader = blobs.read(&part.hash)?;
            let mut bytes = Vec::new();
            while let Some(chunk) = reader.next_chunk()? {
                bytes.extend(chunk);
            }
            Ok::<_, DaemonError>(bytes)
        })?;
        texts.push(String::from_utf8_lossy(&bytes).into_owned());
    }
    Ok(texts)
}

pub(super) fn joined(texts: &[String]) -> String {
    let Some((last, others)) = texts.split_last() else {
        return String::new();
    };
    // Many a text ends with its line, and the next one begins after one empty line.
    let others = others
        .iter()
        .map(|text| text.trim_end_matches(['\r', '\n']));
    let all: Vec<_> = others.chain([last.as_str()]).collect();
    all.join(BETWEEN)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_is_called_by_its_first_line() {
        for (text, expected) in [
            ("\n  cargo test  \nmore", "cargo test"),
            ("https://shop.example/a?b", "https   shop.example a b"),
            ("../../etc/passwd", "etc passwd"),
            ("\n \t", "text"),
            ("ž\u{7}x", "ž x"),
        ] {
            assert_eq!(title(text), expected, "{text:?}");
        }
        assert_eq!(title(&"ž".repeat(200)).chars().count(), TITLE);
    }
}
