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
fn all_cores_of_a_hot_processor_are_one_warning() {
    let state = State::default();
    let core = |name: &str, now| Heat {
        name: name.into(),
        now,
        high: Some(1000),
        critical: Some(1000),
    };
    let heat = [
        core("coretemp Core 0", 1004),
        core("coretemp Core 1", 1012),
        core("coretemp Core 2", 700),
    ];
    let seen = Seen {
        disks: &[],
        heat: &heat,
        memory: (50, 100),
    };
    let told: Vec<_> = (0..5).flat_map(|at| state.look(&seen, at).0).collect();
    let words: Vec<_> = told.iter().map(Warning::words).collect();
    assert_eq!(words, ["The processor is too hot: 101 °C (limit 100 °C)"]);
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

#[test]
fn a_machine_without_notices_says_so_once_until_it_can_again() {
    let state = State::default();
    let (new, has_changed) = state.notices(false, 5);
    assert_eq!(new.unwrap().kind, WarningKind::NoNotices);
    assert!(has_changed);
    assert_eq!(state.notices(false, 6), (None, false));
    // What is measured does not end it.
    assert!(kinds(&state, (500, 400, 50)).is_empty());
    assert_eq!(state.now().len(), 1);
    assert_eq!(state.notices(true, 7), (None, true));
    assert!(state.now().is_empty());
    assert_eq!(state.notices(true, 8), (None, false));
}
