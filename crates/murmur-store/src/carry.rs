//! Everything in a store as it was at one moment, and the way back into a new one. This is
//! for backups: it does not depend on how the database keeps things.

use redb::{ReadTransaction, ReadableDatabase, ReadableTable};
use zeroize::Zeroizing;

use crate::{
    Blobs, Hash, Store, StoreError, Stored,
    codec::decode,
    seal::Sealer,
    store::{HEADS, KEY_CHECK, LOG, SETTINGS, log_place, setting_place},
    timeline::Timeline,
};

/// Stored at once, so that a large log does not have to fit in memory.
const AT_ONCE: usize = 2000;

/// One thing that a store has.
pub enum Kept {
    Setting(String, Zeroizing<Vec<u8>>),
    /// Those of one machine come in their order.
    Entry(Stored),
}

/// The store as it was. Later changes do not show, and nothing waits for it.
pub struct Snapshot {
    transaction: ReadTransaction,
    sealer: Sealer,
}

impl Snapshot {
    /// Calls `each` with all settings, and then with all entries. It ends at the first
    /// failure.
    pub fn read<E: From<StoreError>>(
        &self,
        mut each: impl FnMut(Kept) -> Result<(), E>,
    ) -> Result<(), E> {
        let settings = self.transaction.open_table(SETTINGS);
        let settings = settings.map_err(StoreError::from)?;
        for row in settings.iter().map_err(StoreError::from)? {
            let (name, sealed) = row.map_err(StoreError::from)?;
            let name = name.value();
            if name == KEY_CHECK {
                continue;
            }
            let value = self.sealer.open(&setting_place(name), sealed.value())?;
            each(Kept::Setting(name.to_owned(), Zeroizing::new(value)))?;
        }
        let log = self.transaction.open_table(LOG).map_err(StoreError::from)?;
        for row in log.iter().map_err(StoreError::from)? {
            let (key, sealed) = row.map_err(StoreError::from)?;
            let (author, sequence) = key.value();
            let bytes = self
                .sealer
                .open(&log_place(author, sequence), sealed.value())?;
            let (entry, received) = decode(murmur_core::MachineId(author), sequence, &bytes)
                .ok_or_else(|| StoreError::Damaged("a log entry is too short".into()))?;
            each(Kept::Entry(Stored { entry, received }))?;
        }
        Ok(())
    }
}

impl Store {
    pub fn snapshot(&self) -> Result<Snapshot, StoreError> {
        self.held.with(|database| {
            Ok(Snapshot {
                transaction: database.begin_read()?,
                sealer: self.sealer.again(),
            })
        })
    }

    /// Puts what a snapshot had into this store. Only for a new one, which nobody uses if
    /// this fails. An entry that would leave a gap is an error, since a part of the log
    /// would be missing.
    pub fn fill(
        &self,
        all: impl Iterator<Item = Result<Kept, StoreError>>,
    ) -> Result<(), StoreError> {
        let mut all = all.peekable();
        while all.peek().is_some() {
            self.held.with(|database| {
                let transaction = database.begin_write()?;
                {
                    let mut log = transaction.open_table(LOG)?;
                    let mut heads = transaction.open_table(HEADS)?;
                    let mut settings = transaction.open_table(SETTINGS)?;
                    let mut timeline = Timeline::open(&transaction)?;
                    for kept in all.by_ref().take(AT_ONCE) {
                        match kept? {
                            Kept::Setting(name, value) => {
                                let sealed = self.sealer.seal(&setting_place(&name), &value)?;
                                settings.insert(name.as_str(), sealed.as_slice())?;
                            }
                            Kept::Entry(Stored { entry, received }) => {
                                let author = entry.author.0;
                                let head = heads.get(author)?.map_or(0, |head| head.value());
                                if head.checked_add(1) != Some(entry.sequence) {
                                    let gap = "an entry of the log is missing";
                                    return Err(StoreError::Damaged(gap.into()));
                                }
                                let key = (author, entry.sequence);
                                let sealed = self.seal(&entry, received)?;
                                log.insert(key, sealed.as_slice())?;
                                if !entry.is_short() {
                                    timeline.place(key, entry.timestamp, received)?;
                                }
                                heads.insert(author, entry.sequence)?;
                            }
                        }
                    }
                }
                Ok(transaction.commit()?)
            })?;
        }
        Ok(())
    }
}

impl Blobs {
    /// All complete files: those of this machine and those that it received.
    pub fn all(&self) -> Result<Vec<Hash>, StoreError> {
        let mut found = Vec::new();
        for folder in [&self.folder, &self.received] {
            for entry in std::fs::read_dir(folder)? {
                let name = entry?.file_name();
                found.extend(name.to_str().and_then(hash_of));
            }
        }
        found.sort_unstable();
        found.dedup();
        Ok(found)
    }

    /// The size on the disk, which is a little more than that of the contents.
    pub fn stored_size(&self, hash: &Hash) -> u64 {
        let own = std::fs::metadata(self.own_path(hash));
        let found = own.or_else(|_| std::fs::metadata(self.received_path(hash)));
        found.map_or(0, |found| found.len())
    }
}

/// The name of a complete file is its hash, and no other name is one.
fn hash_of(name: &str) -> Option<Hash> {
    if name.len() != 64 || !name.is_ascii() {
        return None;
    }
    let mut hash = [0; 32];
    for (at, byte) in hash.iter_mut().enumerate() {
        *byte = u8::from_str_radix(name.get(2 * at..2 * at + 2)?, 16).ok()?;
    }
    Some(hash)
}
