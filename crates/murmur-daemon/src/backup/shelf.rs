//! Where backups are, what they are called, and which ones stay.

use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};

use jiff::{Timestamp, civil::DateTime, tz::TimeZone};
use murmur_core::{Label, MachineId};
use murmur_proto::{BACKUP_ENDING, BackupFile};

use crate::{
    DaemonError,
    house::{House, hex},
    hub::Hub,
    profile::Profile,
};

const FOLDER: &str = "backups";
/// Beside the own ones: what other machines leave here, one folder for each.
const OTHERS: &str = "others";
/// Only files that begin like this are deleted when they are old.
const AUTOMATIC: &str = "auto-";
const STAMP: &str = "%Y%m%d-%H%M%S";
const DAY: u64 = 24 * 60 * 60 * 1000;
const WEEK: u64 = 7 * DAY;
/// Of old ones, one stays for each of this many weeks.
const WEEKS: u64 = 4;

pub(super) fn usual(house: &House) -> PathBuf {
    house.folder.join(FOLDER)
}

/// The folder for what this machine keeps of another one.
pub(super) fn of_other(house: &House, machine: MachineId) -> PathBuf {
    usual(house).join(OTHERS).join(hex(&machine.0))
}

/// Creates the usual folder. One that the Human chose must be there, since it may be on a
/// disk that is not connected.
pub(super) fn ready(house: &House, folder: &Path) -> Result<(), DaemonError> {
    if folder.starts_with(usual(house)) {
        Profile::open(folder)?;
    }
    Ok(())
}

pub(super) fn name(kind: &str, machine: &Label, at: u64) -> String {
    let at = i64::try_from(at).unwrap_or_default();
    let at = Timestamp::from_millisecond(at).unwrap_or_default();
    format!("{kind}{machine}-{}.{BACKUP_ENDING}", at.strftime(STAMP))
}

pub(super) fn automatic(machine: &Label, at: u64) -> String {
    name(AUTOMATIC, machine, at)
}

/// When it was made, in Unix milliseconds, by its name.
fn made(name: &str) -> Option<u64> {
    let name = name.strip_suffix(BACKUP_ENDING)?.strip_suffix('.')?;
    let stamp = name.get(name.len().checked_sub(15)?..)?;
    let at = DateTime::strptime(STAMP, stamp).ok()?;
    let at = TimeZone::UTC.to_timestamp(at).ok()?;
    at.as_millisecond().try_into().ok()
}

/// Which of them stay: all of the last 7 days, and then the oldest one of each week. The
/// weeks are those of the calendar, or none would ever get older than 7 days.
fn staying(all: &[u64], now: u64) -> BTreeSet<u64> {
    let mut all = all.to_vec();
    all.sort_unstable();
    let mut weeks = BTreeSet::new();
    all.retain(|at| {
        let age = now.saturating_sub(*at);
        age < WEEK || age < (WEEKS + 1) * WEEK && weeks.insert(at / WEEK)
    });
    // If nothing is new, something old is better than nothing.
    all.into_iter().collect()
}

/// Deletes automatic ones that are too old. The newest one always stays. `own`: only those
/// of this machine, since several can use one folder, such as one on the network. Then also
/// what a crash left there unfinished.
pub(super) fn tidy(folder: &Path, own: Option<&Label>, now: u64) -> std::io::Result<()> {
    let mut all = Vec::new();
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let whole = name.strip_suffix(".part").unwrap_or(&name);
        let is_its = own.is_none_or(|own| named(Path::new(whole)).as_ref() == Some(own));
        let Some(at) = made(whole).filter(|_| is_its && whole.starts_with(AUTOMATIC)) else {
            continue;
        };
        match whole == name {
            true => all.push((at, entry.path())),
            false => fs::remove_file(entry.path())?,
        }
    }
    let times: Vec<_> = all.iter().map(|(at, _)| *at).collect();
    let staying = staying(&times, now);
    let newest = times.iter().max().copied();
    for (at, path) in all {
        if !staying.contains(&at) && Some(at) != newest {
            fs::remove_file(path)?;
        }
    }
    Ok(())
}

fn files(folder: &Path, of: Option<&Label>) -> Vec<BackupFile> {
    let Ok(all) = fs::read_dir(folder) else {
        return Vec::new();
    };
    let file = |entry: fs::DirEntry| {
        let name = entry.file_name().to_string_lossy().into_owned();
        let at = made(&name)?;
        Some(BackupFile {
            bytes: entry.metadata().ok()?.len(),
            file: entry.path(),
            at,
            of: of.cloned(),
        })
    };
    all.flatten().filter_map(file).collect()
}

/// Those in the folder of the automatic ones, in the usual one, and of other machines. The
/// newest first.
pub(super) fn list(house: &House, folder: &Path, group: Option<&Hub>) -> Vec<BackupFile> {
    let usual = usual(house);
    let mut all = files(folder, None);
    if folder != usual {
        all.extend(files(&usual, None));
    }
    let others = fs::read_dir(usual.join(OTHERS)).into_iter().flatten();
    for other in others.flatten() {
        let found = files(&other.path(), None).into_iter().map(|mut file| {
            file.of = owner(&other.path(), group).or_else(|| named(&file.file));
            file
        });
        all.extend(found);
    }
    all.sort_by(|one, other| (other.at, &one.file).cmp(&(one.at, &other.file)));
    all
}

fn owner(folder: &Path, group: Option<&Hub>) -> Option<Label> {
    let machines = group?.with(|active| Ok::<_, DaemonError>(active.engine.machines()));
    let id = folder.file_name()?.to_str()?;
    let mut machines = machines.ok()?.into_iter();
    machines.find_map(|(machine, name)| (hex(&machine.0) == id).then_some(name))
}

/// The machine in the name of a file, for one that is gone.
fn named(file: &Path) -> Option<Label> {
    let name = file.file_name()?.to_str()?.strip_prefix(AUTOMATIC)?;
    let end = name.len().checked_sub(BACKUP_ENDING.len() + 1 + 15 + 1)?;
    name.get(..end)?.parse().ok()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    /// 1 January 2027, a Friday.
    const NOW: u64 = 1_798_761_600_000;

    #[test]
    fn a_name_tells_when_and_of_what() {
        let name = automatic(&"desk".parse().unwrap(), NOW + 1_000);
        assert_eq!(name, "auto-desk-20270101-000001.murmur-backup");
        assert_eq!(made(&name), Some(NOW + 1_000));
        assert_eq!(named(Path::new(&name)).unwrap().as_str(), "desk");
        for other in ["", "x.murmur-backup", "auto-desk.txt", "é.murmur-backup"] {
            assert_eq!(made(other), None, "{other}");
        }
    }

    /// One each day for a year, and each day what is too old goes.
    #[test]
    fn a_week_of_days_and_four_weeks_stay() {
        let mut kept: Vec<u64> = Vec::new();
        for day in 0..365 {
            let now = NOW + day * DAY;
            kept.push(now);
            kept = staying(&kept, now).into_iter().collect();
            if day > 40 {
                let (new, old): (Vec<u64>, Vec<u64>) =
                    kept.iter().partition(|at| now - **at < WEEK);
                assert_eq!(new.len(), 7, "day {day}");
                assert!((4..=5).contains(&old.len()), "day {day}: {}", old.len());
                assert!(now - old[0] >= 3 * WEEK, "day {day}");
            }
        }
    }

    #[test]
    fn only_automatic_ones_are_deleted_and_never_the_last_one() {
        let folder = tempfile::tempdir().unwrap();
        let desk: Label = "desk".parse().unwrap();
        let old = [automatic(&desk, NOW), name("murmur-", &desk, NOW)];
        for name in old.iter().map(String::as_str).chain(["other.txt"]) {
            fs::write(folder.path().join(name), "x").unwrap();
        }
        let count = || fs::read_dir(folder.path()).unwrap().count();
        tidy(folder.path(), None, NOW + 100 * DAY).unwrap();
        assert_eq!(count(), 3);
        let new = automatic(&desk, NOW + 100 * DAY);
        fs::write(folder.path().join(&new), "x").unwrap();
        tidy(folder.path(), None, NOW + 100 * DAY).unwrap();
        assert_eq!(count(), 3);
        assert!(!folder.path().join(&old[0]).exists() && folder.path().join(new).exists());
    }

    /// Two machines that save to one folder. Each one tidies up only after itself.
    #[test]
    fn what_another_machine_left_in_the_same_folder_stays() {
        let folder = tempfile::tempdir().unwrap();
        let [desk, other]: [Label; 2] = ["desk", "desk-2"].map(|name| name.parse().unwrap());
        let files = [
            automatic(&desk, NOW),
            automatic(&desk, NOW + 100 * DAY),
            automatic(&other, NOW),
            format!("{}.part", automatic(&desk, NOW + DAY)),
            format!("{}.part", automatic(&other, NOW + DAY)),
        ];
        for name in &files {
            fs::write(folder.path().join(name), "x").unwrap();
        }
        tidy(folder.path(), Some(&desk), NOW + 100 * DAY).unwrap();
        let is_there = files.map(|name| folder.path().join(name).exists());
        assert_eq!(is_there, [false, true, true, false, true]);
    }
}
