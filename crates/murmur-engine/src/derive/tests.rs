//! Counts the work of a start, which every update and every boot waits for.

use murmur_net::MachineKey;
use murmur_store::Store;
use tempfile::TempDir;

use super::*;
use crate::{MainChoice, Session};

fn engine(folder: &TempDir, seed: u8) -> Engine {
    let key = |seed: u8| MachineKey::from_seed(&[seed; 32]).unwrap();
    let store = Store::open(&folder.path().join(seed.to_string()), &[seed; 32]).unwrap();
    let session = Session {
        id: [7; 16],
        founder: key(1).id(),
    };
    Engine::open(store, key(seed), session).unwrap()
}

fn copy(engine: &mut Engine, count: u64) {
    for n in 0..count {
        engine.copy_text(n.to_string(), 2_000 + n).unwrap();
    }
}

fn sync(from: &Engine, to: &mut Engine) {
    loop {
        let entries = from.missing_from(to.versions(), 200).unwrap();
        if entries.is_empty() {
            return;
        }
        to.receive(entries, 9_000).unwrap();
    }
}

/// The founder's choice comes before the other machine in the log, and who made
/// it matters to that one.
fn chosen_then_joined(folder: &TempDir, between: u64) -> Engine {
    let (mut founder, mut other) = (engine(folder, 1), engine(folder, 2));
    founder.found("alpha".parse().unwrap(), 1_000).unwrap();
    let choice = MainChoice {
        page: true,
        main: founder.id(),
        order: Vec::new(),
    };
    founder.choose_main(choice, 1_000).unwrap();
    copy(&mut founder, between);
    let name = "beta".parse().unwrap();
    founder.admit(other.id(), name, 1_500).unwrap();
    copy(&mut founder, 400 - between);
    sync(&founder, &mut other);
    other
}

fn entries(engine: &Engine) -> u64 {
    let nothing = VersionVector::default();
    let all = engine.versions.missing_from(&nothing);
    all.map(|range| range.last).sum()
}

#[test]
fn what_is_learned_early_does_not_make_a_start_read_everything_twice() {
    let folder = tempfile::tempdir().unwrap();
    let mut other = chosen_then_joined(&folder, 0);
    let read = other.rebuild().unwrap();
    assert!(read > entries(&other), "the case is gone");
    assert!(read <= entries(&other) + 10, "{read} entries");
    assert!(other.main_choice().is_some());
    assert_eq!(other.rebuild().unwrap(), read);
}

#[test]
fn what_is_learned_late_is_applied_to_everything_before() {
    let folder = tempfile::tempdir().unwrap();
    let mut other = chosen_then_joined(&folder, 300);
    assert_eq!(other.rebuild().unwrap(), 2 * entries(&other));
    assert!(other.main_choice().is_some());
}
