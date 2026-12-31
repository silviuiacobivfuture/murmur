//! Tells the Human once when a disk is almost full, the machine is too hot, or its
//! memory is short. It says so again only after it was better in between.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
};

use murmur_core::{Label, MachineId};
use murmur_machine::Reading;
use murmur_proto::{Disk, Heat, MachineReply, Warning, WarningKind, WarningLimits};
use serde::{Deserialize, Serialize};
use tokio::task::block_in_place;

use crate::{
    DaemonError, MachineError,
    house::House,
    hub::{Hub, lock, now},
    profile::{Profile, WARNINGS},
};

/// Smaller ones, such as those that a system starts from, are full on purpose.
const SMALLEST_DISK: u64 = 8_000_000_000;
/// Heat and memory go up for a moment all the time. This many looks in a row count.
const LOOKS: u32 = 3;
/// How much better it must be, in tenths of a percent or of a degree.
const BETTER_DISK: u16 = 20;
const BETTER_MEMORY: u16 = 30;
const BETTER_HEAT: i32 = 50;
/// What another machine warns of is told here only if it is new.
const NEW_MILLIS: u64 = 10 * 60 * 1000;
/// Warnings of other machines that are remembered.
const MOST_TOLD: usize = 200;

/// Belongs to this machine, whatever rooms it is in.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    limits: WarningLimits,
    now: Vec<Warning>,
}

#[derive(Default)]
pub(super) struct State {
    kept: Mutex<Kept>,
    /// Looks in a row that were bad, by what they are about.
    bad: Mutex<HashMap<(WarningKind, String), u32>>,
    folder: OnceLock<PathBuf>,
}

impl State {
    pub(super) fn load(&self, folder: &Path) {
        let _ = self.folder.set(folder.to_owned());
        let kept = Profile::open(folder).and_then(|profile| profile.load(WARNINGS));
        // Damage here only means that it warns once more.
        *lock(&self.kept) = kept.ok().flatten().unwrap_or_default();
    }

    pub(super) fn now(&self) -> Vec<Warning> {
        lock(&self.kept).now.clone()
    }

    pub(super) fn show(&self) -> MachineReply {
        let Kept { limits, now } = lock(&self.kept).clone();
        MachineReply::Warnings { limits, now }
    }

    /// Counts from the next look on. What is off now is no longer shown.
    pub(super) fn set(&self, limits: WarningLimits) -> Result<(), DaemonError> {
        let mut kept = lock(&self.kept);
        kept.now.retain(|warning| match warning.kind {
            WarningKind::DiskFull => limits.disk > 0,
            WarningKind::TooHot => limits.heat,
            WarningKind::MemoryShort | WarningKind::Other => limits.memory > 0,
        });
        kept.limits = limits;
        self.save(&kept)
    }

    fn save(&self, kept: &Kept) -> Result<(), DaemonError> {
        let Some(folder) = self.folder.get() else {
            return Ok(());
        };
        block_in_place(|| Profile::open(folder)?.save(WARNINGS, kept))
    }

    /// Returns what is new.
    fn look(&self, reading: &Seen<'_>, at: u64) -> (Vec<Warning>, bool) {
        let mut kept = lock(&self.kept);
        let before = kept.now.clone();
        let mut bad = lock(&self.bad);
        let mut seen = Vec::new();
        for (kind, about, state) in states(reading, &kept.limits) {
            let key = (kind, about);
            let is_known = before
                .iter()
                .any(|one| (one.kind, &one.about) == (kind, &key.1));
            let looks = bad.entry(key.clone()).or_default();
            *looks = match state {
                Level::Bad => looks.saturating_add(1),
                _ => 0,
            };
            let enough = if kind == WarningKind::DiskFull {
                1
            } else {
                LOOKS
            };
            let stays = is_known && state != Level::Good;
            if stays || *looks >= enough {
                seen.push(key);
            }
        }
        bad.retain(|key, looks| *looks > 0 || seen.contains(key));
        kept.now
            .retain(|one| seen.contains(&(one.kind, one.about.clone())));
        let is_new = |(kind, about): &(WarningKind, String)| {
            !before
                .iter()
                .any(|one| (one.kind, &one.about) == (*kind, about))
        };
        let new: Vec<_> = seen
            .into_iter()
            .filter(is_new)
            .map(|(kind, about)| Warning {
                kind,
                about,
                since: at,
            })
            .collect();
        kept.now.extend(new.iter().cloned());
        let has_changed = kept.now != before;
        if has_changed {
            // Without it, it warns once more after a restart.
            let _ = self.save(&kept);
        }
        (new, has_changed)
    }
}

/// What the warnings are about.
struct Seen<'a> {
    disks: &'a [Disk],
    heat: &'a [Heat],
    /// Available, and all.
    memory: (u64, u64),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Level {
    Good,
    /// Not bad enough for a warning, and not good enough to end one.
    Between,
    Bad,
}

const fn level(is_bad: bool, is_good: bool) -> Level {
    match (is_bad, is_good) {
        (true, _) => Level::Bad,
        (_, true) => Level::Good,
        _ => Level::Between,
    }
}

fn share(part: u64, all: u64) -> u16 {
    u16::try_from(part.saturating_mul(1000) / all.max(1)).unwrap_or(1000)
}

fn states(reading: &Seen<'_>, limits: &WarningLimits) -> Vec<(WarningKind, String, Level)> {
    let mut found = Vec::new();
    let is_large = |disk: &&Disk| !disk.removable && disk.total >= SMALLEST_DISK;
    for disk in reading
        .disks
        .iter()
        .filter(is_large)
        .filter(|_| limits.disk > 0)
    {
        let free = share(disk.available, disk.used + disk.available);
        let is_bad = free < limits.disk && disk.available < limits.disk_bytes;
        let is_good = free >= limits.disk.saturating_add(BETTER_DISK)
            || disk.available >= limits.disk_bytes.saturating_add(limits.disk_bytes / 5);
        let state = level(is_bad, is_good);
        found.push((WarningKind::DiskFull, disk.place.clone(), state));
    }
    // Several sensors can have one name, and the worst of them counts.
    let mut hot: HashMap<&str, Level> = HashMap::new();
    for heat in reading.heat.iter().filter(|_| limits.heat) {
        let limit = heat.high.into_iter().chain(heat.critical).min();
        let Some(limit) = limit else { continue };
        let state = level(heat.now >= limit, heat.now < limit - BETTER_HEAT);
        let worst = hot.entry(&heat.name).or_insert(state);
        if state == Level::Bad || *worst == Level::Good {
            *worst = state;
        }
    }
    let hot = hot.into_iter();
    found.extend(hot.map(|(name, state)| (WarningKind::TooHot, name.to_owned(), state)));
    let (available, total) = reading.memory;
    if limits.memory > 0 && total > 0 {
        let free = share(available, total);
        let is_good = free >= limits.memory.saturating_add(BETTER_MEMORY);
        let state = level(free < limits.memory, is_good);
        found.push((WarningKind::MemoryShort, String::new(), state));
    }
    found
}

/// Looks at what was measured, and tells what is new.
pub(super) fn check(house: &House, reading: &Reading) {
    let rooms = house.rooms();
    let Some(room) = rooms.iter().find(|room| room.hub.is_in_room()) else {
        return;
    };
    let hub = &room.hub;
    let seen = Seen {
        disks: &reading.disks,
        heat: &reading.heat,
        memory: (reading.memory.available, reading.memory.total),
    };
    let (new, has_changed) = hub.fleet.gauges.warnings.look(&seen, now());
    if has_changed {
        for room in &rooms {
            room.hub.changed();
        }
    }
    let Some(name) = hub.machine_name(hub.key.id()) else {
        return;
    };
    for warning in new {
        hub.problem(&MachineError::Warns(name.clone(), warning).into());
    }
}

/// Another machine told about itself. The Human may sit at this one.
pub(crate) fn heard(hub: &Hub, machine: MachineId) {
    let is_ours = hub.with(|active| Ok::<_, DaemonError>(active.engine.is_same_human(machine)));
    let (Ok(true), Some(facts)) = (is_ours, hub.fleet.of(machine)) else {
        return;
    };
    let name = hub.machine_name(machine);
    for warning in new_of(hub, &facts.warnings, name.as_ref()) {
        if let Some(name) = &name {
            hub.problem(&MachineError::Warns(name.clone(), warning).into());
        }
    }
}

fn new_of(hub: &Hub, warnings: &[Warning], name: Option<&Label>) -> Vec<Warning> {
    let mut told = lock(&hub.fleet.gauges.told);
    if told.len() > MOST_TOLD {
        told.clear();
    }
    let is_new = |warning: &&Warning| {
        let key = format!("{name:?} {:?} {}", warning.kind, warning.about);
        warning.since.abs_diff(now()) < NEW_MILLIS && told.insert((key, warning.since))
    };
    warnings.iter().filter(is_new).cloned().collect()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use murmur_proto::{DiskKind, Known, Missing};

    use super::*;

    const GB: u64 = 1_000_000_000;

    fn kinds(state: &State, (free, heat, memory): (u64, i32, u64)) -> Vec<WarningKind> {
        let disk = Disk {
            place: "/".into(),
            device: String::new(),
            file_system: "ext4".into(),
            kind: DiskKind::Unknown,
            removable: false,
            total: 1000 * GB,
            used: (1000 - free) * GB,
            available: free * GB,
            purgeable: Known::Missing(Missing::NotOnThisSystem),
        };
        let heat = Heat {
            name: "CPU".into(),
            now: heat,
            high: Some(900),
            critical: Some(1000),
        };
        let seen = Seen {
            disks: &[disk],
            heat: &[heat],
            memory: (memory * GB, 100 * GB),
        };
        let (new, _) = state.look(&seen, 1);
        new.into_iter().map(|warning| warning.kind).collect()
    }

    #[test]
    fn a_full_disk_is_told_once_until_it_was_better() {
        let state = State::default();
        // Less than a tenth, but still much.
        assert!(kinds(&state, (80, 400, 50)).is_empty());
        assert_eq!(kinds(&state, (40, 400, 50)), [WarningKind::DiskFull]);
        assert!(kinds(&state, (40, 400, 50)).is_empty());
        // A little better, and worse again.
        assert!(kinds(&state, (55, 400, 50)).is_empty());
        assert_eq!(state.now().len(), 1);
        assert!(kinds(&state, (40, 400, 50)).is_empty());
        assert!(kinds(&state, (70, 400, 50)).is_empty());
        assert!(state.now().is_empty());
        assert_eq!(kinds(&state, (40, 400, 50)), [WarningKind::DiskFull]);
    }

    #[test]
    fn heat_and_memory_count_only_if_they_stay() {
        let state = State::default();
        let bad = (500, 950, 2);
        assert!(kinds(&state, bad).is_empty());
        assert!(kinds(&state, bad).is_empty());
        assert!(kinds(&state, (500, 400, 50)).is_empty());
        assert!(kinds(&state, bad).is_empty());
        assert!(kinds(&state, bad).is_empty());
        let both = [WarningKind::TooHot, WarningKind::MemoryShort];
        assert_eq!(kinds(&state, bad), both);
        assert!(kinds(&state, bad).is_empty());
    }

    #[test]
    fn what_is_off_does_not_warn_and_a_restart_does_not_warn_again() {
        let folder = tempfile::tempdir().unwrap();
        let state = State::default();
        state.load(folder.path());
        assert_eq!(kinds(&state, (40, 400, 50)), [WarningKind::DiskFull]);
        let again = State::default();
        again.load(folder.path());
        assert!(kinds(&again, (40, 400, 50)).is_empty());
        let limits = WarningLimits {
            disk: 0,
            ..WarningLimits::default()
        };
        again.set(limits).unwrap();
        assert!(again.now().is_empty());
        assert!(kinds(&again, (1, 400, 50)).is_empty());
    }
}
