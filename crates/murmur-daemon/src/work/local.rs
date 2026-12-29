//! Reads pages of an open transcript: the newest, older ones, or what is new.

use std::{
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    io,
};

use murmur_core::has_secret;
use murmur_proto::{
    Actor, At, BLOCK_BYTES, BlockAsk, BlockText, Cursor, WORK_BYTES, WORK_ENTRIES, WORK_TEXT,
    WorkEntry, WorkKind, WorkPage, WorkState,
};

use super::{
    lines::{Backwards, Forwards, Place, Source, Step},
    notes::name_subagents,
    open::Found,
    parse::{Piece, Record, record},
};

/// Bytes of entries on a page. The rest of `WORK_BYTES` is for what is around
/// them, and for the subagents, which are added last.
const MOST: usize = WORK_BYTES - 16 * 1024;
/// How much of a file shows whether it is still the same one.
const HEAD: usize = 4 * 1024;

/// What was read, and whether there is more to read at once.
#[derive(Debug, Default)]
pub(super) struct Reading {
    pub(super) page: WorkPage,
    pub(super) is_paused: bool,
}

impl Reading {
    /// Without any entries.
    pub(super) fn of(state: WorkState) -> Self {
        Self {
            page: WorkPage {
                state,
                ..WorkPage::default()
            },
            is_paused: false,
        }
    }
}

/// A transcript that is being read, and what its cursors begin with.
struct Transcript {
    source: Source,
    mark: u64,
}

impl Transcript {
    fn new(file: fs::File) -> io::Result<Self> {
        let mut hasher = DefaultHasher::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            let metadata = file.metadata()?;
            (metadata.dev(), metadata.ino()).hash(&mut hasher);
        }
        let mut source = Source::new(file)?;
        // The number of a deleted file is used again, but no two transcripts
        // begin with the same record.
        let length = source.size.min(HEAD as u64) as usize;
        let head = source.read(0, length)?;
        let first = head.split_inclusive(|byte| *byte == b'\n').next();
        first.unwrap_or_default().hash(&mut hasher);
        let mark = hasher.finish();
        Ok(Self { source, mark })
    }

    fn cursor(&self, place: Place) -> Cursor {
        let Place { at, inside } = place;
        let inside = inside.map(|inside| format!("-{inside}"));
        Cursor(format!(
            "{:016x}-{at}{}",
            self.mark,
            inside.unwrap_or_default()
        ))
    }

    /// `None` if it is not from this file, or can no longer be.
    fn place(&mut self, cursor: &Cursor) -> io::Result<Option<Place>> {
        let mut parts = cursor.0.split('-');
        let mark = parts.next().and_then(|mark| {
            let is_mark = mark.len() == 16;
            is_mark.then(|| u64::from_str_radix(mark, 16).ok())?
        });
        let at = parts.next().and_then(|at| at.parse().ok());
        let inside = parts.next().map(str::parse).transpose();
        let (Some(mark), Some(at), Ok(inside), None) = (mark, at, inside, parts.next()) else {
            return Ok(None);
        };
        let is_here = mark == self.mark
            && at <= self.source.size
            && inside.is_none_or(|inside| inside <= self.source.size)
            && (inside.is_some() || self.source.is_start(at)?);
        Ok(is_here.then_some(Place { at, inside }))
    }
}

/// Entries of whole lines, until a page is full.
#[derive(Default)]
struct Collected {
    lines: Vec<Vec<WorkEntry>>,
    count: usize,
    bytes: usize,
    skipped: u32,
}

impl Collected {
    /// Returns false, and takes nothing, if there is no room for it.
    fn add(&mut self, entries: Vec<WorkEntry>, skipped: u32) -> bool {
        let bytes: usize = entries.iter().map(size).sum();
        let is_full = self.count + entries.len() > WORK_ENTRIES || self.bytes + bytes > MOST;
        if is_full && self.count > 0 && !entries.is_empty() {
            return false;
        }
        self.count += entries.len();
        self.bytes += bytes;
        self.skipped = self.skipped.saturating_add(skipped);
        if !entries.is_empty() {
            self.lines.push(entries);
        }
        true
    }
}

/// Bytes as JSON.
fn size(entry: &WorkEntry) -> usize {
    serde_json::to_vec(entry).map_or(MOST, |json| json.len() + 1)
}

pub(super) fn page(found: Found, at: &At) -> Reading {
    match read(found, at) {
        Ok(Some(read)) => read,
        Ok(None) => Reading::of(WorkState::Changed),
        Err(error) => Reading::of(after(&error)),
    }
}

/// What an error while reading means.
fn after(error: &io::Error) -> WorkState {
    match error.kind() {
        // The file became shorter in the meantime.
        io::ErrorKind::UnexpectedEof => WorkState::Changed,
        _ => WorkState::Missing,
    }
}

/// `None` if the cursor is not from this file.
fn read(found: Found, at: &At) -> io::Result<Option<Reading>> {
    let mut transcript = Transcript::new(found.file)?;
    let in_subagent = found.is_subagent;
    let place = match at {
        At::Newest => None,
        At::Before(cursor) | At::After(cursor) => match transcript.place(cursor)? {
            None => return Ok(None),
            place => place,
        },
    };
    let mut read = match (at, place) {
        (At::After(_), Some(place)) => forwards(&mut transcript, place, in_subagent)?,
        (_, place) => backwards(&mut transcript, place, in_subagent)?,
    };
    name_subagents(&mut read.page.entries, &found.subagents);
    Ok(Some(read))
}

fn backwards(
    transcript: &mut Transcript,
    from: Option<Place>,
    in_subagent: bool,
) -> io::Result<Reading> {
    let mut lines = match from {
        Some(place) => Backwards::from(place),
        None => Backwards::newest(&transcript.source),
    };
    lines.settle(&mut transcript.source)?;
    let newer = lines.position();
    let mut collected = Collected::default();
    let (older, is_paused) = loop {
        let before = lines.position();
        match lines.next(&mut transcript.source)? {
            Step::Paused(place) => break (Some(place), true),
            Step::End(_) => break (None, false),
            step => {
                let (entries, skipped) = shown(transcript, step, in_subagent);
                if !collected.add(entries, skipped) {
                    break (Some(before), false);
                }
            }
        }
    };
    collected.lines.reverse();
    Ok(Reading {
        page: WorkPage {
            entries: collected.lines.into_iter().flatten().collect(),
            older: older.map(|place| transcript.cursor(place)),
            newer: Some(transcript.cursor(newer)),
            state: WorkState::Ok,
            skipped: collected.skipped,
        },
        is_paused,
    })
}

fn forwards(transcript: &mut Transcript, from: Place, in_subagent: bool) -> io::Result<Reading> {
    let mut lines = Forwards::from(from);
    let mut collected = Collected::default();
    let mut after = from;
    let is_paused = loop {
        match lines.next(&mut transcript.source)? {
            Step::Paused(place) => {
                after = place;
                break true;
            }
            Step::End(place) => {
                after = place;
                break false;
            }
            step => {
                let end = lines.position();
                let (entries, skipped) = shown(transcript, step, in_subagent);
                if !collected.add(entries, skipped) {
                    break true;
                }
                after = end;
            }
        }
    };
    Ok(Reading {
        page: WorkPage {
            entries: collected.lines.into_iter().flatten().collect(),
            older: (from.at > 0).then(|| transcript.cursor(from)),
            newer: Some(transcript.cursor(after)),
            state: WorkState::Ok,
            skipped: collected.skipped,
        },
        is_paused,
    })
}

/// The entries of a line, and how much of it is not shown.
fn shown(transcript: &Transcript, step: Step, in_subagent: bool) -> (Vec<WorkEntry>, u32) {
    match step {
        Step::Line { start, bytes, .. } => {
            let cursor = transcript.cursor(Place::start_of_line(start));
            let record = record(&bytes, in_subagent);
            let skipped = record.skipped;
            (entries(&cursor, &record), skipped)
        }
        Step::TooLong { start, end } => {
            let cursor = transcript.cursor(Place::start_of_line(start));
            let text = "Something too large to show here".to_owned();
            let notice = Piece::new(Actor::System, WorkKind::Notice, text);
            let mut entry = entry(&cursor, 0, None, &notice, WORK_TEXT);
            entry.size = end.saturating_sub(start);
            (vec![entry], 0)
        }
        Step::Paused(_) | Step::End(_) => (Vec::new(), 0),
    }
}

/// Cuts the texts, and all the more if one line would fill more than a page.
fn entries(cursor: &Cursor, record: &Record) -> Vec<WorkEntry> {
    let mut limit = WORK_TEXT;
    loop {
        let pieces = record.pieces.iter().enumerate();
        let entries: Vec<_> = pieces
            .map(|(block, piece)| entry(cursor, block as u16, record.at, piece, limit))
            .collect();
        if limit == 0 || entries.iter().map(size).sum::<usize>() <= MOST {
            return entries;
        }
        limit /= 2;
    }
}

fn entry(cursor: &Cursor, block: u16, at: Option<u64>, piece: &Piece, limit: usize) -> WorkEntry {
    let end = piece.text.floor_char_boundary(limit);
    WorkEntry {
        cursor: cursor.clone(),
        block,
        at,
        actor: piece.actor,
        kind: piece.kind,
        name: piece.name.clone(),
        text: piece.text[..end].to_owned(),
        size: piece.picture.unwrap_or(piece.text.len() as u64),
        is_cut: end < piece.text.len(),
        failed: piece.failed,
        // Also if it is in the part that is not here yet.
        sensitive: has_secret(&piece.text),
        call: piece.call.clone(),
        subagent: piece.subagent.clone(),
    }
}

/// A part of one text.
pub(super) fn block(found: Found, ask: &BlockAsk) -> BlockText {
    let state = |state| BlockText {
        state,
        ..BlockText::default()
    };
    match read_block(found, ask) {
        Ok(Some(text)) => text,
        Ok(None) => state(WorkState::Changed),
        Err(error) => state(after(&error)),
    }
}

fn read_block(found: Found, ask: &BlockAsk) -> io::Result<Option<BlockText>> {
    let mut transcript = Transcript::new(found.file)?;
    let place = transcript.place(&ask.cursor)?;
    let Some(place) = place.filter(|place| place.inside.is_none()) else {
        return Ok(None);
    };
    let step = Forwards::from(place).next(&mut transcript.source)?;
    let Step::Line { bytes, .. } = step else {
        return Ok(Some(BlockText::default()));
    };
    let record = record(&bytes, found.is_subagent);
    let Some(piece) = record.pieces.get(usize::from(ask.block)) else {
        return Ok(None);
    };
    Ok(Some(part(&piece.text, ask.offset)))
}

fn part(text: &str, offset: u64) -> BlockText {
    let start = usize::try_from(offset).unwrap_or(usize::MAX);
    let start = text.floor_char_boundary(start.min(text.len()));
    let rest = &text[start..];
    // The numbers around the text need some room as well.
    let mut space = BLOCK_BYTES - 256;
    let end = rest.char_indices().find_map(|(at, c)| {
        let bytes = match c {
            '"' | '\\' | '\n' | '\r' | '\t' | '\u{8}' | '\u{c}' => 2,
            '\0'..='\u{1f}' => 6,
            c => c.len_utf8(),
        };
        match space.checked_sub(bytes) {
            Some(left) => {
                space = left;
                None
            }
            None => Some(at),
        }
    });
    BlockText {
        text: rest[..end.unwrap_or(rest.len())].to_owned(),
        next: end.map(|end| (start + end) as u64),
        state: WorkState::Ok,
    }
}

#[cfg(unix)]
#[cfg(test)]
#[path = "local_tests.rs"]
mod tests;
