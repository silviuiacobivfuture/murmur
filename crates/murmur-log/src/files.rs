//! The files of the log: one that grows, and the full ones before it.

use std::{
    fs::{self, File, OpenOptions},
    io::{self, BufRead, BufReader, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use murmur_proto::{LogLevel, LogPart, LogRecord};

const CURRENT: &str = "log.jsonl";
const ENDING: &str = "jsonl";
/// The records about a start or a stop of murmur have this in `about`.
pub const RUN: &str = "run:";
/// Longer ones are not from murmur.
const MAX_LINE: usize = 16 * 1024;

#[derive(Debug, Clone, Copy)]
pub struct Limits {
    /// Of one file.
    pub file_bytes: u64,
    /// Full files beside the one that grows.
    pub files: usize,
    /// In milliseconds. Full files whose newest record is older are deleted.
    pub age: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            file_bytes: 4 * 1024 * 1024,
            files: 4,
            age: 14 * 24 * 60 * 60 * 1000,
        }
    }
}

/// Which records somebody wants to see. Empty lists and `None` leave nothing out.
#[derive(Debug, Clone, Default)]
pub struct Wanted {
    pub parts: Vec<LogPart>,
    /// This level and worse ones.
    pub level: Option<LogLevel>,
    /// Unix milliseconds.
    pub since: u64,
    /// Not after this time. 0 if it does not matter.
    pub until: u64,
    /// Only after the record with this number.
    pub after: u64,
    /// In the text, the code or what it is about, in any case.
    pub text: String,
    /// Only what the other machines of the Human keep too, see `is_critical`.
    pub critical: bool,
    /// At most the newest this many.
    pub limit: usize,
}

impl Wanted {
    fn fits(&self, record: &LogRecord) -> bool {
        let has_text = || {
            let text = self.text.to_lowercase();
            let fields = [&record.text, &record.why, &record.code, &record.about];
            fields.iter().any(|it| it.to_lowercase().contains(&text))
        };
        record.number > self.after
            && record.at >= self.since
            && (self.until == 0 || record.at <= self.until)
            && (!self.critical || is_critical(record))
            && self.level.is_none_or(|level| record.level >= level)
            && (self.parts.is_empty() || self.parts.contains(&record.part))
            && (self.text.is_empty() || has_text())
    }
}

/// What helps to find out why a machine is gone: warnings, errors, and its starts and stops.
pub fn is_critical(record: &LogRecord) -> bool {
    record.level >= LogLevel::Warning || record.about.starts_with(RUN)
}

pub(crate) struct Files {
    folder: PathBuf,
    limits: Limits,
    file: File,
    bytes: u64,
    next: u64,
}

impl Files {
    pub(crate) fn open(folder: &Path, limits: Limits, first: u64) -> io::Result<Self> {
        fs::create_dir_all(folder)?;
        let path = folder.join(CURRENT);
        let last = names(folder)?
            .iter()
            .rev()
            .find_map(|path| records(path).ok()?.map(|one| one.number).max());
        let mut file = open(&path)?;
        // A line that a power failure cut must not spoil the next one.
        if !ends_with_line(&path)? {
            file.write_all(b"\n")?;
        }
        let bytes = file.metadata()?.len();
        Ok(Self {
            folder: folder.into(),
            limits,
            file,
            bytes,
            next: last.map_or(first, |last| last + 1),
        })
    }

    /// Gives it its number, or keeps the one that it has from another machine. One that is
    /// here already is left out.
    pub(crate) fn write(&mut self, mut record: LogRecord) -> io::Result<()> {
        if record.number == 0 {
            record.number = self.next;
        } else if record.number < self.next {
            return Ok(());
        }
        let next = record.number + 1;
        let mut line = serde_json::to_vec(&record)?;
        line.push(b'\n');
        if self.bytes > 0 && self.bytes + line.len() as u64 > self.limits.file_bytes {
            self.turn(record.at)?;
        }
        // In one piece, so that a reader never sees half of it.
        self.file.write_all(&line)?;
        self.bytes += line.len() as u64;
        self.next = next;
        Ok(())
    }

    /// Puts the full file aside, and deletes what is too old or too much.
    fn turn(&mut self, now: u64) -> io::Result<()> {
        let full = self.folder.join(format!("log-{:020}.{ENDING}", self.next));
        let current = self.folder.join(CURRENT);
        fs::rename(&current, full)?;
        self.file = open(&current)?;
        self.bytes = 0;
        let mut full = names(&self.folder)?;
        full.retain(|path| *path != current);
        let extra = full.len().saturating_sub(self.limits.files);
        for (index, path) in full.iter().enumerate() {
            let is_old = || {
                let newest = records(path).ok()?.map(|one| one.at).max()?;
                Some(newest + self.limits.age < now)
            };
            if index < extra || is_old().unwrap_or(false) {
                fs::remove_file(path)?;
            }
        }
        Ok(())
    }
}

/// Numbers go on growing if somebody deletes the log, since other machines remember the last
/// one that they got.
pub(crate) fn first() -> u64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    now.map_or(1, |now| now.as_millis() as u64)
}

/// The newest that fit, oldest first. Reads the files without the one who writes them.
pub(crate) fn read(folder: &Path, wanted: &Wanted) -> io::Result<Vec<LogRecord>> {
    let mut found = Vec::new();
    for path in names(folder)?.iter().rev() {
        let here = match records(path) {
            Ok(records) => records,
            // It was deleted in between.
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error),
        };
        let mut is_older = false;
        let mut here: Vec<_> = here
            .inspect(|record| is_older |= record.number <= wanted.after)
            .filter(|record| wanted.fits(record))
            .collect();
        here.reverse();
        found.extend(here);
        if is_older || found.len() >= wanted.limit {
            break;
        }
    }
    found.truncate(wanted.limit);
    found.reverse();
    // The file that grew can have been put aside between two reads.
    found.dedup_by_key(|record| record.number);
    Ok(found)
}

/// Oldest first, the one that grows last.
fn names(folder: &Path) -> io::Result<Vec<PathBuf>> {
    let mut full = Vec::new();
    let mut current = None;
    for entry in fs::read_dir(folder)? {
        let path = entry?.path();
        let name = path.file_name().and_then(|name| name.to_str());
        match name {
            Some(CURRENT) => current = Some(path),
            Some(name) if name.starts_with("log-") && name.ends_with(ENDING) => full.push(path),
            _ => {}
        }
    }
    full.sort();
    full.extend(current);
    Ok(full)
}

/// Lines that are no records are left out: half of one after a power failure, or those of
/// a newer murmur.
fn records(path: &Path) -> io::Result<impl Iterator<Item = LogRecord> + use<>> {
    let lines = BufReader::new(File::open(path)?).split(b'\n');
    let lines = lines.map_while(Result::ok);
    Ok(lines
        .filter(|line| line.len() <= MAX_LINE)
        .filter_map(|line| serde_json::from_slice(&line).ok()))
}

fn ends_with_line(path: &Path) -> io::Result<bool> {
    use std::io::{Read, Seek, SeekFrom};
    let mut file = File::open(path)?;
    if file.metadata()?.len() == 0 {
        return Ok(true);
    }
    file.seek(SeekFrom::End(-1))?;
    let mut last = [0];
    file.read_exact(&mut last)?;
    Ok(last == *b"\n")
}

/// Only for the Human whose murmur this is.
fn open(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.create(true).append(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)
}
