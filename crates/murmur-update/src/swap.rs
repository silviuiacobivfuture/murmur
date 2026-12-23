//! Puts a new program in place and takes it back if it does not work.
//!
//! Everything is prepared in a hidden folder beside the program, so each change
//! is a rename within one file system. A note records an update that has not
//! been confirmed yet, so the next run can finish the job after a crash.

use std::{
    fs::{self, File, TryLockError},
    io::{self, ErrorKind, Read},
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

use aws_lc_rs::digest;
use semver::Version;
use tempfile::TempDir;

use crate::{Progress, Service, UpdateError, location, release::hex};

const STAGING: &str = ".murmur-update-";
const LOCK: &str = ".murmur-update.lock";
const NOTE: &str = ".murmur-update.note";

/// The program's folder, locked against other updates.
#[derive(Debug)]
pub(crate) struct Place {
    program: PathBuf,
    previous: PathBuf,
    note: PathBuf,
    staging: TempDir,
    // After the staging folder, so that this is dropped last.
    _lock: Lock,
}

/// The system releases it when the process ends, also after a crash.
#[derive(Debug)]
struct Lock(File);

impl Drop for Lock {
    fn drop(&mut self) {
        // Closing is not enough: a process that another thread is starting
        // shares the open file for a moment.
        let _ = self.0.unlock();
    }
}

/// An update whose health check has not passed yet.
struct Unconfirmed {
    new: Version,
    old: Version,
    /// Tells whether the program is still the one this note is about.
    checksum: String,
}

impl Unconfirmed {
    fn read(note: &Path) -> Option<Self> {
        let text = fs::read_to_string(note).ok()?;
        let mut lines = text.lines();
        Some(Self {
            new: Version::parse(lines.next()?).ok()?,
            old: Version::parse(lines.next()?).ok()?,
            checksum: lines.next()?.to_owned(),
        })
    }
}

/// Stands for a crash at this point in the tests, and does nothing otherwise.
fn step() {
    #[cfg(test)]
    tests::crash_here();
}

impl Place {
    /// Locks the folder of `program`, which must be resolved already.
    pub fn open(program: PathBuf) -> Result<Self, UpdateError> {
        location::check(&program)?;
        let folder = program.parent().unwrap_or(Path::new(".")).to_path_buf();
        let failed = |error: &io::Error| UpdateError::file(&folder, error);
        let lock = File::options()
            .write(true)
            .create(true)
            .truncate(false)
            .open(folder.join(LOCK))
            .map_err(|error| failed(&error))?;
        match lock.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => return Err(UpdateError::Busy),
            Err(TryLockError::Error(error)) => return Err(failed(&error)),
        }
        remove_leftovers(&folder);
        let staging = tempfile::Builder::new()
            .prefix(STAGING)
            .tempdir_in(&folder)
            .map_err(|error| failed(&error))?;
        Ok(Self {
            previous: location::previous(&program),
            note: folder.join(NOTE),
            program,
            staging,
            _lock: Lock(lock),
        })
    }

    pub fn program(&self) -> &Path {
        &self.program
    }

    pub fn previous(&self) -> &Path {
        &self.previous
    }

    /// A path for a temporary file, on the same file system as the program.
    pub fn temporary(&self, name: &str) -> PathBuf {
        self.staging.path().join(name)
    }

    /// Finishes an update that was interrupted before it was confirmed.
    pub fn settle(&self, service: &mut dyn Service) -> Result<(), UpdateError> {
        let Some(pending) = Unconfirmed::read(&self.note) else {
            return self.forget();
        };
        // It may have stopped before the swap, or murmur was installed anew.
        let same = checksum(&self.program).is_ok_and(|sum| sum == pending.checksum);
        if !same || !self.previous.exists() {
            return self.forget();
        }
        self.confirm(service, &pending.new, &pending.old, None)
    }

    /// Replaces the program with `staged`, which must be on the disk already,
    /// and keeps the current one as the previous version.
    pub fn activate(
        &self,
        staged: &Path,
        new: &Version,
        old: &Version,
        service: &mut dyn Service,
    ) -> Result<(), UpdateError> {
        service.progress(Progress::Installing);
        let failed = |path: &Path, error: &io::Error| UpdateError::file(path, error);
        if !self.program.exists() {
            // Something removed it, so there is nothing to keep.
            replace(staged, &self.program, &self.temporary("aside"))
                .map_err(|error| failed(&self.program, &error))?;
            return service.confirm(&self.program, new).map_err(|reason| {
                UpdateError::ServiceDown {
                    restored: new.clone(),
                    reason,
                }
            });
        }

        let older = if self.previous.exists() {
            let copy = self.temporary("older");
            duplicate(&self.previous, &copy).map_err(|error| failed(&copy, &error))?;
            Some(copy)
        } else {
            None
        };
        let keep = self.temporary("keep");
        duplicate(&self.program, &keep).map_err(|error| failed(&keep, &error))?;
        step();
        self.write_note(staged, new, old)
            .map_err(|error| failed(&self.note, &error))?;
        step();
        let swapped = replace(&keep, &self.previous, &self.temporary("aside-previous"))
            .map_err(|error| failed(&self.previous, &error))
            .and_then(|()| {
                step();
                replace(staged, &self.program, &self.temporary("aside"))
                    .map_err(|error| failed(&self.program, &error))
            });
        if let Err(error) = swapped {
            self.reset_previous(older.as_deref());
            let _ = self.forget();
            return Err(error);
        }
        self.sync();
        step();
        self.confirm(service, new, old, older.as_deref())
    }

    /// Asks whether the program works, and puts the previous one back if not.
    /// `older` then becomes the previous version again.
    fn confirm(
        &self,
        service: &mut dyn Service,
        new: &Version,
        old: &Version,
        older: Option<&Path>,
    ) -> Result<(), UpdateError> {
        service.progress(Progress::Confirming);
        let Err(reason) = service.confirm(&self.program, new) else {
            step();
            return self.forget();
        };
        service.progress(Progress::Restoring);
        step();
        // A copy is put back, so the previous version stays until that worked.
        let back = self.temporary("back");
        duplicate(&self.previous, &back)
            .and_then(|()| replace(&back, &self.program, &self.temporary("aside-failed")))
            .map_err(|error| UpdateError::Restore {
                program: self.program.clone(),
                previous: self.previous.clone(),
                reason: format!("{reason}; then: {error}"),
            })?;
        step();
        self.reset_previous(older);
        step();
        self.sync();
        let _ = self.forget();
        match service.confirm(&self.program, old) {
            Ok(()) => Err(UpdateError::Unhealthy {
                version: new.clone(),
                restored: old.clone(),
                reason,
            }),
            Err(again) => Err(UpdateError::ServiceDown {
                restored: old.clone(),
                reason: again,
            }),
        }
    }

    /// Without an older version there is nothing useful to go back to. Failing
    /// here only leaves a spare copy behind.
    fn reset_previous(&self, older: Option<&Path>) {
        let _ = match older {
            Some(older) => replace(older, &self.previous, &self.temporary("aside-older")),
            None => fs::remove_file(&self.previous),
        };
    }

    fn write_note(&self, staged: &Path, new: &Version, old: &Version) -> io::Result<()> {
        let draft = self.temporary("note");
        fs::write(&draft, format!("{new}\n{old}\n{}\n", checksum(staged)?))?;
        // Synced through a writable handle, which Windows requires.
        File::options().write(true).open(&draft)?.sync_all()?;
        fs::rename(&draft, &self.note)?;
        self.sync();
        Ok(())
    }

    fn forget(&self) -> Result<(), UpdateError> {
        match fs::remove_file(&self.note) {
            Err(error) if error.kind() != ErrorKind::NotFound => {
                Err(UpdateError::file(&self.note, &error))
            }
            _ => Ok(()),
        }
    }

    /// Makes the renames survive a power cut, where the system supports it.
    fn sync(&self) {
        if let Some(folder) = self.program.parent() {
            let _ = File::open(folder).and_then(|folder| folder.sync_all());
        }
    }
}

/// Removes what a crashed update left. The lock is held, so nobody uses it.
fn remove_leftovers(folder: &Path) {
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let ours = entry.file_name().to_string_lossy().starts_with(STAGING);
        if ours && entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

pub(crate) fn checksum(path: &Path) -> io::Result<String> {
    let mut file = File::open(path)?;
    let mut hash = digest::Context::new(&digest::SHA256);
    let mut buffer = vec![0; 64 * 1024];
    loop {
        match file.read(&mut buffer)? {
            0 => return Ok(hex(hash.finish().as_ref())),
            count => hash.update(buffer.get(..count).unwrap_or_default()),
        }
    }
}

/// A second name for the same file costs no space. Some file systems have none.
pub(crate) fn duplicate(from: &Path, to: &Path) -> io::Result<()> {
    if fs::hard_link(from, to).is_ok() {
        return Ok(());
    }
    fs::copy(from, to)?;
    File::options().write(true).open(to)?.sync_all()
}

/// Moves `from` over `to` in one step where the system allows it.
fn replace(from: &Path, to: &Path, aside: &Path) -> io::Result<()> {
    match fs::rename(from, to) {
        // Windows cannot replace a program that is running, only rename it.
        Err(_) if cfg!(windows) && to.exists() => replace_running(from, to, aside),
        result => result,
    }
}

/// There is no program at `to` for a moment. If murmur is stopped right then,
/// the previous version is complete and can be run to repair it.
fn replace_running(from: &Path, to: &Path, aside: &Path) -> io::Result<()> {
    fs::rename(to, aside)?;
    let mut tries = 0;
    loop {
        match fs::rename(from, to) {
            Ok(()) => return Ok(()),
            // Virus scanners open new files for a moment.
            Err(_) if tries < 20 => {
                tries += 1;
                thread::sleep(Duration::from_millis(50));
            }
            Err(error) => {
                fs::rename(aside, to)?;
                return Err(error);
            }
        }
    }
}

#[cfg(test)]
mod tests;
