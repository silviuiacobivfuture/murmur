//! The log, its time index and settings. Calls block on disk; run them on a
//! blocking thread.

use std::{
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};

use murmur_core::{Entry, MachineId, Range, Timestamp, VersionVector};
use redb::{ReadableDatabase, ReadableTable, TableDefinition, TableError};
use zeroize::Zeroizing;

use crate::{
    StoreError,
    codec::{decode, encode},
    database::{Disk, Held, Space},
    seal::Sealer,
    timeline::{MOVED, TIMELINE, Timeline, shown_at},
};

pub(crate) type LogKey = ([u8; 32], u64);

pub(crate) const LOG: TableDefinition<LogKey, &[u8]> = TableDefinition::new("log");
pub(crate) const HEADS: TableDefinition<[u8; 32], u64> = TableDefinition::new("heads");
pub(crate) const SETTINGS: TableDefinition<&str, &[u8]> = TableDefinition::new("settings");
/// How much was deleted since the file was last compacted.
const RELEASED: TableDefinition<(), u64> = TableDefinition::new("released");

pub(crate) const KEY_CHECK: &str = "internal.key_check";
/// The value of `KEY_CHECK`. Raised when older versions could not use the data;
/// a version that raises it must also convert the older form.
const FORMAT: &[u8] = b"1";
/// Compacting is not worth the wait for less than this.
const COMPACT_BYTES: u64 = 16 * 1024 * 1024;

/// Changes that are stored together or not at all.
#[derive(Debug, Default)]
pub struct Batch<'a> {
    /// Duplicates and entries that would leave a gap are skipped. Signatures
    /// must already have been checked.
    pub entries: &'a [Entry],
    pub settings: &'a [(&'static str, Vec<u8>)],
    /// Entries that lose their body. They leave the history, but not the log.
    pub shorten: &'a [(MachineId, u64)],
    /// Kept with each new entry.
    pub received: u64,
    /// The present time. New entries that claim to be from well after it are
    /// shown as written now.
    pub present: Option<u64>,
    /// Does the same to entries that were stored earlier.
    pub pull_back: bool,
}

/// An entry and when this machine received it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stored {
    pub entry: Entry,
    pub received: u64,
}

/// An entry and its unique place in this machine's history.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    pub entry: Entry,
    pub at: Timestamp,
}

pub struct Store {
    pub(crate) held: Held,
    pub(crate) sealer: Sealer,
    opened: AtomicU64,
}

impl Store {
    pub fn open(path: &Path, key: &[u8; 32]) -> Result<Self, StoreError> {
        let store = Self::open_on(Disk::file(path), key)?;
        // Nothing else uses the database yet, so now is the time.
        store.compact_if_worthwhile(path);
        Ok(store)
    }

    pub fn open_on(disk: Disk, key: &[u8; 32]) -> Result<Self, StoreError> {
        let store = Self {
            held: Held::open(disk)?,
            sealer: Sealer::new(key),
            opened: AtomicU64::new(0),
        };
        store.create_tables()?;
        match store.setting(KEY_CHECK) {
            Ok(Some(format)) if format.as_slice() == FORMAT => {}
            Ok(Some(_)) => return Err(StoreError::OtherFormat),
            Ok(None) => store.set_setting(KEY_CHECK, FORMAT)?,
            Err(StoreError::Damaged(_)) => return Err(StoreError::WrongKey),
            Err(error) => return Err(error),
        }
        Ok(store)
    }

    /// Writes only the first time, so that a full disk prevents no start.
    fn create_tables(&self) -> Result<(), StoreError> {
        self.held.with(|database| {
            match database.begin_read()?.open_table(RELEASED) {
                Ok(_) => return Ok(()),
                Err(TableError::TableDoesNotExist(_)) => {}
                Err(error) => return Err(error.into()),
            }
            let transaction = database.begin_write()?;
            transaction.open_table(LOG)?;
            transaction.open_table(TIMELINE)?;
            transaction.open_table(MOVED)?;
            transaction.open_table(HEADS)?;
            transaction.open_table(SETTINGS)?;
            transaction.open_table(RELEASED)?;
            Ok(transaction.commit()?)
        })
    }

    /// A failure leaves the database as it was, only larger than it could be.
    fn compact_if_worthwhile(&self, path: &Path) {
        let size = std::fs::metadata(path).map_or(0, |data| data.len());
        let released = self.released().unwrap_or(0);
        let has_space = self.space().is_ok_and(|space| space.free > size / 4);
        if released >= COMPACT_BYTES && released >= size / 4 && has_space {
            let _ = self.compact();
        }
    }

    /// Gives the space of deleted entries back to the disk. Nothing else can use
    /// the store until it is done.
    pub fn compact(&self) -> Result<(), StoreError> {
        self.held.compact()?;
        self.held.with(|database| {
            let transaction = database.begin_write()?;
            transaction.open_table(RELEASED)?.remove(())?;
            Ok(transaction.commit()?)
        })
    }

    /// Bytes deleted since the last compaction and not used again yet.
    pub fn released(&self) -> Result<u64, StoreError> {
        self.held.with(|database| {
            let table = database.begin_read()?.open_table(RELEASED)?;
            Ok(table.get(())?.map_or(0, |bytes| bytes.value()))
        })
    }

    pub fn space(&self) -> Result<Space, StoreError> {
        self.held.space()
    }

    /// Stores entries as received at the time they were written, and returns how
    /// many were new.
    pub fn append(&self, entries: &[Entry]) -> Result<usize, StoreError> {
        let received = entries.iter().map(|entry| entry.timestamp.millis).max();
        self.commit(&Batch {
            entries,
            received: received.unwrap_or(0),
            ..Batch::default()
        })
    }

    /// Stores a batch atomically and durably, with a single wait for the disk.
    /// Returns how many entries were new.
    pub fn commit(&self, batch: &Batch<'_>) -> Result<usize, StoreError> {
        self.held.with(|database| {
            let transaction = database.begin_write()?;
            let added = self.write(&transaction, batch)?;
            transaction.commit()?;
            Ok(added)
        })
    }

    fn write(
        &self,
        transaction: &redb::WriteTransaction,
        batch: &Batch<'_>,
    ) -> Result<usize, StoreError> {
        let present = batch.present.unwrap_or(u64::MAX);
        let mut added = 0;
        let mut log = transaction.open_table(LOG)?;
        let mut heads = transaction.open_table(HEADS)?;
        let mut settings = transaction.open_table(SETTINGS)?;
        let mut timeline = Timeline::open(transaction)?;
        if batch.pull_back {
            timeline.pull_back(present)?;
        }
        for entry in batch.entries {
            let author = entry.author.0;
            let head = heads.get(author)?.map_or(0, |head| head.value());
            if head.checked_add(1) != Some(entry.sequence) {
                continue;
            }
            let key = (author, entry.sequence);
            let sealed = self.seal(entry, batch.received)?;
            log.insert(key, sealed.as_slice())?;
            if !entry.is_short() {
                timeline.place(key, entry.timestamp, present)?;
            }
            heads.insert(author, entry.sequence)?;
            added += 1;
        }
        let written: usize = batch.entries.iter().map(|entry| entry.body.len()).sum();
        let mut released = 0;
        for (author, sequence) in batch.shorten {
            let key = (author.0, *sequence);
            let Some(stored) = log.get(key)?.map(|row| self.read(key, row.value())) else {
                continue;
            };
            let mut stored = stored?;
            released += stored.entry.body.len() as u64;
            timeline.remove(key, stored.entry.timestamp)?;
            stored.entry.body.clear();
            let sealed = self.seal(&stored.entry, stored.received)?;
            log.insert(key, sealed.as_slice())?;
        }
        let mut table = transaction.open_table(RELEASED)?;
        let before = table.get(())?.map_or(0, |bytes| bytes.value());
        let after = before
            .saturating_add(released)
            .saturating_sub(written as u64);
        if after != before {
            table.insert((), after)?;
        }
        for (name, value) in batch.settings {
            let sealed = self.sealer.seal(&setting_place(name), value)?;
            settings.insert(*name, sealed.as_slice())?;
        }
        Ok(added)
    }

    pub fn versions(&self) -> Result<VersionVector, StoreError> {
        self.held.with(|database| {
            let heads = database.begin_read()?.open_table(HEADS)?;
            heads
                .iter()?
                .map(|row| {
                    let (author, head) = row?;
                    Ok((MachineId(author.value()), head.value()))
                })
                .collect()
        })
    }

    /// Reads up to `limit` entries of a range, oldest first.
    pub fn entries(&self, range: Range, limit: usize) -> Result<Vec<Entry>, StoreError> {
        let stored = self.stored(range, limit)?;
        Ok(stored.into_iter().map(|stored| stored.entry).collect())
    }

    /// As `entries`, with the time each was received.
    pub fn stored(&self, range: Range, limit: usize) -> Result<Vec<Stored>, StoreError> {
        self.held.with(|database| {
            let log = database.begin_read()?.open_table(LOG)?;
            let author = range.author.0;
            log.range((author, range.first)..=(author, range.last))?
                .take(limit)
                .map(|row| {
                    let (key, sealed) = row?;
                    self.read(key.value(), sealed.value())
                })
                .collect()
        })
    }

    /// Reads one entry as it is shown in the history.
    pub fn shown(&self, author: MachineId, sequence: u64) -> Result<Option<Shown>, StoreError> {
        self.held.with(|database| {
            let transaction = database.begin_read()?;
            let key = (author.0, sequence);
            let log = transaction.open_table(LOG)?;
            let Some(sealed) = log.get(key)? else {
                return Ok(None);
            };
            let entry = self.read(key, sealed.value())?.entry;
            let at = shown_at(&transaction.open_table(MOVED)?, key, entry.timestamp)?;
            Ok(Some(Shown { entry, at }))
        })
    }

    /// The time of the newest entry in the history.
    pub fn newest(&self) -> Result<Option<Timestamp>, StoreError> {
        self.held.with(|database| {
            let timeline = database.begin_read()?.open_table(TIMELINE)?;
            let Some((time, _)) = timeline.last()? else {
                return Ok(None);
            };
            let (millis, counter) = time.value();
            Ok(Some(Timestamp { millis, counter }))
        })
    }

    /// Reads up to `limit` entries from all machines, newest first, that are
    /// shown before `before`. No two are shown at the same time, so the time
    /// of a page's last entry continues exactly where it ended. Entries without
    /// a body are left out.
    pub fn timeline(
        &self,
        before: Option<Timestamp>,
        limit: usize,
    ) -> Result<Vec<Shown>, StoreError> {
        self.timeline_of(before, limit, |_, _| true)
    }

    /// As `timeline`, with only those that `accept` wants, by author and
    /// sequence. The others are not even read, so there may be many of them.
    pub fn timeline_of(
        &self,
        before: Option<Timestamp>,
        limit: usize,
        accept: impl Fn(MachineId, u64) -> bool,
    ) -> Result<Vec<Shown>, StoreError> {
        let is_wanted = |(author, sequence): LogKey| accept(MachineId(author), sequence);
        self.held.with(|database| {
            let transaction = database.begin_read()?;
            let log = transaction.open_table(LOG)?;
            let timeline = transaction.open_table(TIMELINE)?;
            let rows = match before {
                Some(Timestamp { millis, counter }) => timeline.range(..(millis, counter))?,
                None => timeline.iter()?,
            };
            rows.rev()
                // A failure is wanted as well, or it would be missed.
                .filter(|row| row.as_ref().map_or(true, |(_, key)| is_wanted(key.value())))
                .take(limit)
                .map(|row| {
                    let (time, key) = row?;
                    let ((millis, counter), key) = (time.value(), key.value());
                    let sealed = log
                        .get(key)?
                        .ok_or_else(|| StoreError::Damaged("a log entry is missing".into()))?;
                    Ok(Shown {
                        entry: self.read(key, sealed.value())?.entry,
                        at: Timestamp { millis, counter },
                    })
                })
                .collect()
        })
    }

    pub fn setting(&self, name: &str) -> Result<Option<Zeroizing<Vec<u8>>>, StoreError> {
        self.held.with(|database| {
            let settings = database.begin_read()?.open_table(SETTINGS)?;
            let Some(sealed) = settings.get(name)? else {
                return Ok(None);
            };
            let value = self.sealer.open(&setting_place(name), sealed.value())?;
            Ok(Some(Zeroizing::new(value)))
        })
    }

    pub fn set_setting(&self, name: &str, value: &[u8]) -> Result<(), StoreError> {
        let sealed = self.sealer.seal(&setting_place(name), value)?;
        self.held.with(|database| {
            let transaction = database.begin_write()?;
            transaction
                .open_table(SETTINGS)?
                .insert(name, sealed.as_slice())?;
            Ok(transaction.commit()?)
        })
    }

    pub(crate) fn seal(&self, entry: &Entry, received: u64) -> Result<Vec<u8>, StoreError> {
        let place = log_place(entry.author.0, entry.sequence);
        self.sealer.seal(&place, &encode(entry, received))
    }

    /// How many entries were decrypted since it was opened. It shows what a request costs
    /// without a clock.
    pub fn entries_read(&self) -> u64 {
        self.opened.load(Ordering::Relaxed)
    }

    pub(crate) fn read(
        &self,
        (author, sequence): LogKey,
        sealed: &[u8],
    ) -> Result<Stored, StoreError> {
        self.opened.fetch_add(1, Ordering::Relaxed);
        let bytes = self.sealer.open(&log_place(author, sequence), sealed)?;
        let (entry, received) = decode(MachineId(author), sequence, &bytes)
            .ok_or_else(|| StoreError::Damaged("a log entry is too short".into()))?;
        Ok(Stored { entry, received })
    }
}

pub(crate) fn log_place(author: [u8; 32], sequence: u64) -> Vec<u8> {
    [b"log".as_slice(), &author, &sequence.to_le_bytes()].concat()
}

pub(crate) fn setting_place(name: &str) -> Vec<u8> {
    [b"setting", name.as_bytes()].concat()
}
