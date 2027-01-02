//! Opens the database, and opens it again after the disk failed.
//!
//! After a failed write the database refuses everything until it is reopened,
//! which returns it to the last completed transaction. That happens before the
//! next use, so a full disk stops nothing for longer than it is full.

use std::{
    io,
    path::{Path, PathBuf},
    sync::{PoisonError, RwLock, RwLockReadGuard},
};

use redb::{Builder, CompactionMode, Database, StorageBackend};

use crate::StoreError;

/// Enough for the few pages in use at a time. The default is 1 GiB.
const CACHE_BYTES: usize = 16 * 1024 * 1024;

/// Room on the disk that holds the data, in bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Space {
    pub free: u64,
    pub total: u64,
}

impl Space {
    /// Of the disk that a folder is on.
    pub fn of(folder: &Path) -> io::Result<Self> {
        Ok(Self {
            free: fs4::available_space(folder)?,
            total: fs4::total_space(folder)?,
        })
    }
}

type Opener = Box<dyn Fn() -> Result<Database, StoreError> + Send + Sync>;
type Measure = Box<dyn Fn() -> io::Result<Space> + Send + Sync>;

/// Where a database is kept.
pub struct Disk {
    open: Opener,
    space: Measure,
}

impl Disk {
    pub(crate) fn file(path: &Path) -> Self {
        let file = path.to_owned();
        let folder: PathBuf = path.parent().unwrap_or(path).to_owned();
        Self {
            open: Box::new(move || {
                let database = builder().create(&file)?;
                restrict(&file)?;
                Ok(database)
            }),
            space: Box::new(move || Space::of(&folder)),
        }
    }

    /// Any other storage, so that tests can let it fail.
    pub fn custom<B: StorageBackend>(
        backend: impl Fn() -> io::Result<B> + Send + Sync + 'static,
        space: impl Fn() -> io::Result<Space> + Send + Sync + 'static,
    ) -> Self {
        Self {
            open: Box::new(move || Ok(builder().create_with_backend(backend()?)?)),
            space: Box::new(space),
        }
    }
}

fn builder() -> Builder {
    let mut builder = Database::builder();
    builder.set_cache_size(CACHE_BYTES);
    builder
}

pub(crate) struct Held {
    disk: Disk,
    /// `None` after a failure, until the next use.
    database: RwLock<Option<Database>>,
}

impl Held {
    pub(crate) fn open(disk: Disk) -> Result<Self, StoreError> {
        let database = (disk.open)()?;
        Ok(Self {
            disk,
            database: RwLock::new(Some(database)),
        })
    }

    pub(crate) fn space(&self) -> Result<Space, StoreError> {
        Ok((self.disk.space)()?)
    }

    pub(crate) fn with<T>(
        &self,
        action: impl FnOnce(&Database) -> Result<T, StoreError>,
    ) -> Result<T, StoreError> {
        let held = self.ready()?;
        let Some(database) = held.as_ref() else {
            return Err(StoreError::Io("the database is closed".into()));
        };
        let result = action(database);
        drop(held);
        if matches!(result, Err(StoreError::Io(_) | StoreError::DiskFull)) {
            // Closing also gives up the file's lock, so this comes first.
            *self
                .database
                .write()
                .unwrap_or_else(PoisonError::into_inner) = None;
        }
        result
    }

    fn ready(&self) -> Result<RwLockReadGuard<'_, Option<Database>>, StoreError> {
        let held = self.database.read().unwrap_or_else(PoisonError::into_inner);
        if held.is_some() {
            return Ok(held);
        }
        drop(held);
        {
            let mut held = self
                .database
                .write()
                .unwrap_or_else(PoisonError::into_inner);
            if held.is_none() {
                *held = Some((self.disk.open)()?);
            }
        }
        Ok(self.database.read().unwrap_or_else(PoisonError::into_inner))
    }

    /// Gives free pages back to the disk. Nothing else can use the database
    /// meanwhile. An interrupted run leaves a valid database.
    pub(crate) fn compact(&self) -> Result<(), StoreError> {
        drop(self.ready()?);
        let mut held = self
            .database
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        let Some(database) = held.as_mut() else {
            return Ok(());
        };
        let result = database.compact(CompactionMode::Balanced);
        if let Err(error) = result {
            *held = None;
            return Err(StoreError::Io(error.to_string()));
        }
        Ok(())
    }
}

#[cfg(unix)]
fn restrict(path: &Path) -> Result<(), StoreError> {
    use std::{fs, os::unix::fs::PermissionsExt};
    fs::set_permissions(path, fs::Permissions::from_mode(0o600))
        .map_err(|error| StoreError::Io(error.to_string()))
}

/// Windows profile folders are already private to the user.
#[cfg(not(unix))]
fn restrict(_: &Path) -> Result<(), StoreError> {
    Ok(())
}
