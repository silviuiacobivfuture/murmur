//! Deletes files that nothing needs any more.

use std::{
    collections::HashSet,
    fs,
    path::Path,
    time::{Duration, SystemTime},
};

use crate::{
    Blobs, Hash, Space, StoreError,
    blobs::{DOWNLOADING, IMPORTING, hex},
};

const DAY: Duration = Duration::from_secs(24 * 60 * 60);
/// A download nobody continued for this long is given up.
const ABANDONED: Duration = Duration::from_secs(7 * 24 * 60 * 60);
const SPARE: u64 = 1024 * 1024 * 1024;

/// Bytes to leave free on a disk: 1 GiB, or a twentieth of a small one.
pub fn spare(space: Space) -> u64 {
    SPARE.min(space.total / 20)
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Tidied {
    pub files: u64,
    pub bytes: u64,
}

impl Blobs {
    /// Deletes files that no entry mentions, unfinished ones that were given
    /// up, and the oldest received files if they exceed the limit or the disk is
    /// low. Files in `needed` are not evicted.
    pub fn clean(
        &self,
        mentioned: &HashSet<Hash>,
        needed: &HashSet<Hash>,
        now: SystemTime,
    ) -> Result<Tidied, StoreError> {
        let mentioned: HashSet<_> = mentioned.iter().map(|hash| hex(hash)).collect();
        let mut tidied = Tidied::default();
        for folder in [&self.folder, &self.received] {
            for entry in fs::read_dir(folder)? {
                let path = entry?.path();
                // It may have been renamed or deleted meanwhile.
                let Ok(data) = fs::metadata(&path) else {
                    continue;
                };
                let age = now.duration_since(data.modified()?).unwrap_or_default();
                if data.is_file() && self.is_useless(&path, age, &mentioned) {
                    // Something may still be reading it. The next run tries again.
                    if fs::remove_file(&path).is_ok() {
                        tidied.files += 1;
                        tidied.bytes += data.len();
                    }
                }
            }
        }
        let evicted = self.evict_excess(needed)?;
        tidied.files += evicted.files;
        tidied.bytes += evicted.bytes;
        Ok(tidied)
    }

    /// A file is stored shortly before the entry that mentions it, so a new one
    /// is never useless.
    fn is_useless(&self, path: &Path, age: Duration, mentioned: &HashSet<String>) -> bool {
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        let kind = path.extension().unwrap_or_default();
        if age < DAY || self.is_arriving(&name) {
            return false;
        }
        if kind == IMPORTING {
            return true;
        }
        !mentioned.contains(name.as_ref()) || (kind == DOWNLOADING && age >= ABANDONED)
    }

    /// The bytes used by files from other machines.
    pub fn received_bytes(&self) -> Result<u64, StoreError> {
        let files = self.received_files()?;
        Ok(files.iter().map(|file| file.size).sum())
    }

    /// Whether a file could be stored without filling the disk.
    pub fn has_space(&self, size: u64) -> Result<bool, StoreError> {
        let space = (self.space)()?;
        Ok(space.free > size.saturating_add(nearly_full(space)))
    }
}

/// Below this much, only messages are accepted, so that they still work.
pub fn nearly_full(space: Space) -> u64 {
    spare(space) / 10
}
