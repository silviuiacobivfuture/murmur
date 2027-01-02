//! Keeps received files within a limit by evicting the oldest.
//!
//! An evicted file leaves an empty marker behind. It can be fetched again when
//! someone asks for it, but not automatically, or two files could evict each
//! other for ever.

use std::{
    collections::{BTreeMap, HashSet},
    fs::{self, File},
    path::PathBuf,
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
    time::SystemTime,
};

use crate::{
    Blobs, Hash, StoreError,
    blobs::{DOWNLOADING, hex},
    partial::written,
    tidy::{Tidied, spare},
};

/// Files fetched at once without anyone asking for them.
pub const AUTOMATIC_DOWNLOADS: usize = 4;
const EVICTED: &str = "gone";

#[derive(Debug, Clone, Copy)]
pub struct Limits {
    /// Bytes that all received files may use together.
    pub received: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            received: 10 * 1024 * 1024 * 1024,
        }
    }
}

/// Why a file should not be downloaded without being asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// Enough others are being downloaded. They look for more when they end.
    Busy,
    NoSpace,
}

/// Space promised to downloads that have not finished.
pub(crate) struct Budget {
    /// See `Limits::received`.
    received: AtomicU64,
    promised: Mutex<Promised>,
}

#[derive(Default)]
struct Promised {
    sizes: BTreeMap<Hash, u64>,
    automatic: usize,
}

impl Budget {
    pub(crate) fn new(limits: Limits) -> Self {
        Self {
            received: AtomicU64::new(limits.received),
            promised: Mutex::default(),
        }
    }

    fn limit(&self) -> u64 {
        self.received.load(Ordering::Relaxed)
    }
}

/// Space for one download, given back when dropped.
pub struct Reservation<'a> {
    budget: &'a Budget,
    hash: Hash,
    automatic: bool,
}

impl Drop for Reservation<'_> {
    fn drop(&mut self) {
        let mut promised = lock(&self.budget.promised);
        promised.sizes.remove(&self.hash);
        promised.automatic -= usize::from(self.automatic);
    }
}

pub(crate) struct Received {
    since: SystemTime,
    pub(crate) size: u64,
    /// File name without extension.
    name: String,
    path: PathBuf,
}

impl Blobs {
    /// Applies to the next download or cleanup.
    pub fn set_limits(&self, limits: Limits) {
        self.budget
            .received
            .store(limits.received, Ordering::Relaxed);
    }

    /// Bytes that files from other machines use now.
    pub fn received(&self) -> Result<u64, StoreError> {
        Ok(self.received_files()?.iter().map(|file| file.size).sum())
    }

    /// Makes room for a file nobody asked for, by evicting older ones that are
    /// not in `keep`. Changes nothing if there would still be too little.
    pub fn reserve_automatic(
        &self,
        hash: &Hash,
        size: u64,
        keep: &HashSet<Hash>,
    ) -> Result<Result<Reservation<'_>, Refusal>, StoreError> {
        let mut promised = lock(&self.budget.promised);
        if promised.automatic >= AUTOMATIC_DOWNLOADS || promised.sizes.contains_key(hash) {
            return Ok(Err(Refusal::Busy));
        }
        if !self.evict_for(hash, size, keep, &promised, true)? {
            return Ok(Err(Refusal::NoSpace));
        }
        promised.sizes.insert(*hash, size);
        promised.automatic += 1;
        Ok(Ok(Reservation {
            budget: &self.budget,
            hash: *hash,
            automatic: true,
        }))
    }

    /// Makes room for a file someone asked for. It may exceed the limit if the
    /// other files are all needed, but must fit on the disk.
    pub fn reserve(
        &self,
        hash: &Hash,
        size: u64,
        keep: &HashSet<Hash>,
    ) -> Result<Reservation<'_>, StoreError> {
        let mut promised = lock(&self.budget.promised);
        if !self.evict_for(hash, size, keep, &promised, false)? {
            return Err(StoreError::DiskFull);
        }
        promised.sizes.insert(*hash, size);
        Ok(Reservation {
            budget: &self.budget,
            hash: *hash,
            automatic: false,
        })
    }

    /// Whether the file was here and had to make room for others.
    pub fn was_evicted(&self, hash: &Hash) -> bool {
        self.received_path(hash).with_extension(EVICTED).exists()
    }

    pub(crate) fn forget_eviction(&self, hash: &Hash) {
        // A marker left behind only prevents automatic downloads.
        let _ = fs::remove_file(self.received_path(hash).with_extension(EVICTED));
    }

    /// Returns whether the file fits, and evicts only if it does.
    fn evict_for(
        &self,
        hash: &Hash,
        size: u64,
        keep: &HashSet<Hash>,
        promised: &Promised,
        automatic: bool,
    ) -> Result<bool, StoreError> {
        let own = hex(hash);
        let mut kept: HashSet<String> = keep.iter().map(|hash| hex(hash)).collect();
        kept.extend(promised.sizes.keys().map(|hash| hex(hash)));
        kept.insert(own.clone());

        let mut files = self.received_files()?;
        // What unfinished downloads have written is part of their promise.
        let promised_names: HashSet<_> = promised.sizes.keys().map(|hash| hex(hash)).collect();
        let written: u64 = files
            .iter()
            .filter(|file| file.name == own)
            .map(|file| file.size)
            .sum();
        let arriving: u64 = files
            .iter()
            .filter(|file| promised_names.contains(&file.name))
            .map(|file| file.size)
            .sum();
        let promises = promised
            .sizes
            .values()
            .fold(0, |sum: u64, size| sum.saturating_add(*size));
        let settled: u64 = files
            .iter()
            .filter(|file| file.name != own && !promised_names.contains(&file.name))
            .map(|file| file.size)
            .sum();
        let wanted = settled.saturating_add(promises).saturating_add(size);
        let over_limit = wanted.saturating_sub(self.budget.limit());

        let space = (self.space)()?;
        let reserve = if automatic { spare(space) } else { 0 };
        let coming = promises.saturating_sub(arriving);
        let needed = size
            .saturating_sub(written)
            .saturating_add(coming)
            .saturating_add(reserve);
        let over_disk = needed.saturating_sub(space.free);

        files.retain(|file| !kept.contains(&file.name));
        let evictable: u64 = files.iter().map(|file| file.size).sum();
        if over_disk > evictable || (automatic && over_limit > evictable) {
            return Ok(false);
        }
        let to_free = over_limit.max(over_disk);
        let evicted = self.evict(files, to_free);
        Ok(!automatic || evicted.bytes >= to_free)
    }

    /// Evicts received files that exceed the limit or leave the disk low.
    pub(crate) fn evict_excess(&self, needed: &HashSet<Hash>) -> Result<Tidied, StoreError> {
        let promised = lock(&self.budget.promised);
        let kept: HashSet<_> = needed.iter().chain(promised.sizes.keys()).collect();
        let kept: HashSet<_> = kept.into_iter().map(|hash| hex(hash)).collect();
        let mut files = self.received_files()?;
        let used: u64 = files.iter().map(|file| file.size).sum();
        let space = (self.space)()?;
        let to_free = used
            .saturating_sub(self.budget.limit())
            .max(spare(space).saturating_sub(space.free));
        files.retain(|file| !kept.contains(&file.name));
        Ok(self.evict(files, to_free))
    }

    /// Deletes the oldest of `files` until enough space is free.
    fn evict(&self, mut files: Vec<Received>, to_free: u64) -> Tidied {
        files.sort_by_key(|file| file.since);
        let mut evicted = Tidied::default();
        for file in files {
            if evicted.bytes >= to_free {
                break;
            }
            // Something may still be reading it. Then the next one has to go.
            if fs::remove_file(&file.path).is_ok() {
                evicted.files += 1;
                evicted.bytes += file.size;
                // Without the marker it may be fetched again, which is no harm.
                let _ = File::create(self.received.join(file.name).with_extension(EVICTED));
            }
        }
        evicted
    }

    /// Whether a download of the file is going on.
    pub(crate) fn is_arriving(&self, name: &str) -> bool {
        let promised = lock(&self.budget.promised);
        promised.sizes.keys().any(|hash| hex(hash) == name)
    }

    pub(crate) fn received_files(&self) -> Result<Vec<Received>, StoreError> {
        let mut files = Vec::new();
        for entry in fs::read_dir(&self.received)? {
            let path = entry?.path();
            let Some(name) = path
                .file_stem()
                .map(|name| name.to_string_lossy().into_owned())
            else {
                continue;
            };
            if path.extension().is_some_and(|kind| kind == EVICTED) {
                continue;
            }
            // It may just have been renamed or deleted.
            if let Ok(data) = fs::metadata(&path) {
                files.push(Received {
                    since: data.modified()?,
                    size: match path.extension().is_some_and(|kind| kind == DOWNLOADING) {
                        true => written(&data),
                        false => data.len(),
                    },
                    name,
                    path,
                });
            }
        }
        Ok(files)
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
