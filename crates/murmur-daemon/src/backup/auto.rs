//! Backups that murmur makes by itself. Off until the Human turns it on.

use std::{path::PathBuf, sync::Arc, time::Duration};

use murmur_core::MachineId;
use murmur_proto::{AutoBackup, BackupState, Failure, LogLevel, LogPart};
use serde::{Deserialize, Serialize};
use tokio::{
    task::block_in_place,
    time::{Instant, sleep},
};
use zeroize::Zeroizing;

use super::{
    copies, shelf,
    write::{Key, machine, write},
};
use crate::{
    BackupError, DaemonError,
    house::House,
    hub::{lock, now},
    log::record,
    profile::BACKUPS,
};

/// Parts of the time between two backups.
const LOOKS: u32 = 24;
/// Without a new one for so many times that, murmur warns.
const LATE: u64 = 7;
const CALM: Duration = Duration::from_millis(300);

/// What is kept in `BACKUPS`. It has the key that the password gives, and not the password.
/// Whoever can read it can read the data of murmur as well, so it opens nothing more here.
/// It opens the backups of this machine elsewhere, which have the same data.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Book {
    pub(super) auto: AutoBackup,
    pub(super) key: Option<([u8; 16], [u8; 32])>,
    /// When it was turned on.
    pub(super) since: u64,
    pub(super) last: Option<u64>,
    pub(super) file: Option<PathBuf>,
    pub(super) problem: Option<Failure>,
    warned: u64,
    /// The time of the newest one that each other machine has.
    pub(super) copied: Vec<(MachineId, u64)>,
}

impl Book {
    pub(super) fn folder(&self, house: &House) -> PathBuf {
        let chosen = self.auto.folder.clone();
        chosen.unwrap_or_else(|| shelf::usual(house))
    }
}

pub(super) fn load(house: &House) -> Result<Book, DaemonError> {
    let mut kept = lock(&house.own.backup.book);
    if let Some(book) = &*kept {
        return Ok(book.clone());
    }
    let book: Book = house.profile()?.load(BACKUPS)?.unwrap_or_default();
    *kept = Some(book.clone());
    Ok(book)
}

/// Changes it here and on the disk.
pub(super) fn change(house: &House, action: impl FnOnce(&mut Book)) -> Result<Book, DaemonError> {
    let mut book = load(house)?;
    let mut kept = lock(&house.own.backup.book);
    if let Some(now) = &*kept {
        book = now.clone();
    }
    action(&mut book);
    house.profile()?.save(BACKUPS, &book)?;
    *kept = Some(book.clone());
    Ok(book)
}

/// The Human chose something. Without a new password, the one of before stays.
pub(super) fn set(
    house: &House,
    settings: AutoBackup,
    key: Option<([u8; 16], [u8; 32])>,
) -> Result<(), DaemonError> {
    let word = if settings.on { "on" } else { "off" };
    change(house, |book| {
        if settings.on && !book.auto.on {
            book.since = now();
        }
        // The next one goes to the new place, and has the new password.
        if settings.folder != book.auto.folder || key.is_some() {
            book.last = None;
        }
        book.problem = None;
        book.auto = settings;
        book.key = key.or(book.key);
    })?;
    log(
        house,
        LogLevel::Info,
        format!("Automatic backups are {word}"),
    );
    house.own.backup.poke.notify_one();
    Ok(())
}

pub(super) fn state(house: &House) -> Result<BackupState, DaemonError> {
    let book = load(house)?;
    let folder = book.folder(house);
    let group = house.own.group();
    let (mut copied, mut not_copied) = (Vec::new(), Vec::new());
    if book.auto.on && book.auto.copies {
        for (machine, name) in copies::others(house) {
            let has = book.last.is_some()
                && book
                    .copied
                    .iter()
                    .any(|(id, at)| *id == machine && Some(*at) == book.last);
            match has {
                true => copied.push(name),
                false => not_copied.push(name),
            }
        }
    }
    Ok(BackupState {
        files: shelf::list(house, &folder, group.as_deref()),
        has_secret: book.key.is_some(),
        last: book.last,
        problem: book.problem,
        auto: book.auto,
        folder,
        copied,
        not_copied,
    })
}

/// Since when the newest one is there. A time in the future is a clock that was wrong.
fn is_due(book: &Book, every: u64, now: u64) -> bool {
    book.last
        .is_none_or(|last| now.saturating_sub(last) >= every || last > now + every)
}

fn is_late(book: &Book, every: u64, now: u64) -> Option<u64> {
    let last = book.last.unwrap_or(0).max(book.since);
    let is_late = now.saturating_sub(last) > LATE * every;
    (is_late && now.saturating_sub(book.warned) >= every).then(|| now - last)
}

pub(crate) async fn run(house: Arc<House>) {
    let every = house.timing.backup;
    let mut changes = house.first().hub.fleet.changes.subscribe();
    let mut failed: Option<Instant> = None;
    loop {
        changes.borrow_and_update();
        let pause = every / LOOKS;
        if failed.is_none_or(|at| at.elapsed() >= pause) {
            failed = match step(&house).await {
                Ok(()) => None,
                Err(error) => {
                    note(&house, &error);
                    Some(Instant::now())
                }
            };
        }
        tokio::select! {
            () = house.own.backup.poke.notified() => failed = None,
            changed = changes.changed() => if changed.is_err() { return },
            () = sleep(pause) => {}
        }
        sleep(CALM).await;
    }
}

/// The same failure again is on the screens already, and each of them is in the log.
fn note(house: &House, error: &DaemonError) {
    house.first().hub.problem(error);
    let failure = Failure::from(error);
    let _ = change(house, |book| book.problem = Some(failure));
}

async fn step(house: &Arc<House>) -> Result<(), DaemonError> {
    super::apart::look(house)?;
    let book = load(house)?;
    if !book.auto.on {
        return Ok(());
    }
    let every = house.timing.backup.as_millis() as u64;
    let made = match is_due(&book, every, now()) {
        true => make(house, &book),
        false => Ok(()),
    };
    if let Some(late) = is_late(&load(house)?, every, now()) {
        let late = BackupError::Late(late / every.max(1));
        house.first().hub.problem(&late.into());
        change(house, |book| book.warned = now())?;
    }
    made?;
    copies::send(house).await
}

/// Nobody asks for the password here: the Human gave the key when they turned it on.
fn make(house: &House, book: &Book) -> Result<(), DaemonError> {
    let Ok(_alone) = house.own.backup.alone.try_lock() else {
        return Ok(());
    };
    let (seed, key) = book.key.ok_or(BackupError::NoPassword)?;
    // A machine that left its last room has nothing to lose.
    let Some(machine) = machine(house) else {
        return Ok(());
    };
    let folder = book.folder(house);
    let at = now();
    let key = Key {
        seed,
        key: Zeroizing::new(key),
    };
    let made = block_in_place(|| {
        shelf::ready(house, &folder)?;
        let path = folder.join(shelf::automatic(&machine, at));
        let made = write(house, &path, &key, book.auto.files)?;
        shelf::tidy(&folder, Some(&machine), at)?;
        Ok::<_, DaemonError>(made)
    })?;
    log(
        house,
        LogLevel::Info,
        format!("murmur made a backup of {} bytes", made.bytes),
    );
    change(house, |book| {
        // The name has only seconds.
        book.last = Some(at / 1_000 * 1_000);
        book.file = Some(made.file);
        book.problem = None;
    })?;
    Ok(())
}

pub(super) fn log(house: &House, level: LogLevel, text: String) {
    house
        .first()
        .hub
        .fleet
        .journal
        .write(record(level, LogPart::Murmur, text));
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: u64 = 100;

    #[test]
    fn it_is_due_after_a_day_and_late_after_seven() {
        let mut book = Book {
            since: 1_000,
            ..Book::default()
        };
        assert!(is_due(&book, DAY, 1_000));
        assert_eq!(is_late(&book, DAY, 1_700), None);
        assert_eq!(is_late(&book, DAY, 1_701), Some(701));
        book.last = Some(1_650);
        assert!(!is_due(&book, DAY, 1_749) && is_due(&book, DAY, 1_750));
        assert_eq!(is_late(&book, DAY, 1_701), None);
        // Once a day is enough.
        book.warned = 2_400;
        assert_eq!(is_late(&book, DAY, 2_499), None);
        assert_eq!(is_late(&book, DAY, 2_500), Some(850));
        // The clock was wrong when it was made.
        book.last = Some(9_000);
        assert!(is_due(&book, DAY, 2_500));
    }
}
