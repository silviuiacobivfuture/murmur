//! What happens when the disk fails or fills up.
#![allow(clippy::unwrap_used, clippy::panic)]

use std::{
    fs, io,
    sync::{Arc, Mutex},
};

use murmur_core::{Entry, MachineId, Range, Timestamp};
use murmur_store::{Batch, Disk, Space, Store, StoreError};
use redb::{BackendError, StorageBackend};

const KEY: [u8; 32] = [7; 32];
const A: MachineId = MachineId([1; 32]);

fn entry(sequence: u64, size: usize) -> Entry {
    let body = vec![sequence as u8; size];
    Entry {
        author: A,
        sequence,
        timestamp: Timestamp {
            millis: sequence,
            counter: 0,
        },
        lasting: false,
        hash: *blake3::hash(&body).as_bytes(),
        signature: [9; 64],
        body,
    }
}

/// A disk in memory that fails once it has been written to `left` times.
#[derive(Debug, Default)]
struct State {
    data: Vec<u8>,
    synced: Vec<u8>,
    left: Option<usize>,
    /// Files on it cannot grow, but can be overwritten.
    full: bool,
    /// Whether to keep what a power cut would leave.
    keep: bool,
}

impl State {
    fn spend(&mut self) -> Result<(), BackendError> {
        match &mut self.left {
            Some(0) => Err(io::Error::from(io::ErrorKind::StorageFull).into()),
            Some(left) => {
                *left -= 1;
                Ok(())
            }
            None => Ok(()),
        }
    }
}

#[derive(Debug, Clone, Default)]
struct Flaky(Arc<Mutex<State>>);

impl StorageBackend for Flaky {
    fn len(&self) -> Result<u64, BackendError> {
        Ok(self.0.lock().unwrap().data.len() as u64)
    }

    fn read(&self, offset: u64, out: &mut [u8]) -> Result<(), BackendError> {
        let state = self.0.lock().unwrap();
        let start = offset as usize;
        out.copy_from_slice(&state.data[start..start + out.len()]);
        Ok(())
    }

    fn set_len(&self, len: u64) -> Result<(), BackendError> {
        let mut state = self.0.lock().unwrap();
        if len > state.data.len() as u64 {
            if state.full {
                return Err(io::Error::from(io::ErrorKind::StorageFull).into());
            }
            state.spend()?;
        }
        state.data.resize(len as usize, 0);
        Ok(())
    }

    fn sync_data(&self) -> Result<(), BackendError> {
        let mut state = self.0.lock().unwrap();
        state.spend()?;
        if state.keep {
            state.synced = state.data.clone();
        }
        Ok(())
    }

    fn write(&self, offset: u64, data: &[u8]) -> Result<(), BackendError> {
        let mut state = self.0.lock().unwrap();
        state.spend()?;
        let start = offset as usize;
        state.data[start..start + data.len()].copy_from_slice(data);
        Ok(())
    }
}

fn open(disk: &Flaky) -> Store {
    let disk = disk.clone();
    let space = Space { free: 0, total: 1 };
    let disk = Disk::custom(move || Ok(disk.clone()), move || Ok(space));
    Store::open_on(disk, &KEY).unwrap()
}

fn held(store: &Store) -> Vec<Entry> {
    let all = Range {
        author: A,
        first: 1,
        last: u64::MAX,
    };
    store.entries(all, 1000).unwrap()
}

#[test]
fn a_disk_that_fills_up_at_any_moment_loses_nothing_and_recovers() {
    for power_cut in [false, true] {
        let mut failures = 0;
        for allowed in 0..1000 {
            let disk = Flaky::default();
            disk.0.lock().unwrap().keep = power_cut;
            let store = open(&disk);
            let first = [entry(1, 3000), entry(2, 3000)];
            store.append(&first).unwrap();

            disk.0.lock().unwrap().left = Some(allowed);
            let second = [entry(3, 90_000), entry(4, 10)];
            let batch = Batch {
                entries: &second,
                shorten: &[(A, 1)],
                settings: &[("name", b"x".to_vec())],
                ..Batch::default()
            };
            let result = store.commit(&batch);
            failures += usize::from(result.is_err());
            // Reading still works, or fails cleanly, while it is full.
            let _ = store.versions();
            let store = if power_cut {
                let mut state = disk.0.lock().unwrap();
                state.left = None;
                state.data = state.synced.clone();
                drop(state);
                // The old one can write nothing more to this copy.
                let copy = Flaky(Arc::new(Mutex::new(State {
                    data: disk.0.lock().unwrap().synced.clone(),
                    ..State::default()
                })));
                open(&copy)
            } else {
                disk.0.lock().unwrap().left = None;
                store
            };
            let entries = held(&store);
            let name = store.setting("name").unwrap().is_some();
            match result {
                Ok(added) => {
                    assert_eq!((added, entries.len(), name), (2, 4, true));
                    assert!(entries[0].is_short());
                }
                Err(error) => {
                    assert_eq!(error, StoreError::DiskFull, "after {allowed}");
                    // All of it or nothing.
                    let expected = if name { 4 } else { 2 };
                    assert_eq!(entries.len(), expected, "after {allowed}");
                    assert_eq!(entries[0].is_short(), name);
                }
            }
            let next = entries.len() as u64 + 1;
            assert_eq!(store.append(&[entry(next, 5)]).unwrap(), 1);
            if failures == allowed {
                break;
            }
        }
        assert!(failures > 3, "nothing ever failed");
    }
}

#[test]
fn a_database_can_be_opened_and_read_on_a_full_disk() {
    let disk = Flaky::default();
    let store = open(&disk);
    store.append(&[entry(1, 100)]).unwrap();
    drop(store);
    disk.0.lock().unwrap().full = true;
    let store = open(&disk);
    assert_eq!(held(&store).len(), 1);
    let mut next = 2;
    let error = loop {
        match store.append(&[entry(next, 200_000)]) {
            Ok(_) => next += 1,
            Err(error) => break error,
        }
    };
    assert_eq!(error, StoreError::DiskFull);
    disk.0.lock().unwrap().full = false;
    assert_eq!(held(&store).len() as u64, next - 1);
    store.append(&[entry(next, 200_000)]).unwrap();
}

#[test]
fn space_of_deleted_bodies_returns_to_the_disk_at_the_next_start() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("db");
    let store = Store::open(&path, &KEY).unwrap();
    let size = || fs::metadata(&path).unwrap().len();
    let entries: Vec<_> = (1..=180).map(|n| entry(n, 100_000)).collect();
    store.append(&entries).unwrap();
    let before = size();
    let shorten: Vec<_> = (1..=170).map(|n| (A, n)).collect();
    let batch = Batch {
        shorten: &shorten,
        ..Batch::default()
    };
    store.commit(&batch).unwrap();
    assert_eq!(store.released().unwrap(), 17_000_000);
    drop(store);

    let store = Store::open(&path, &KEY).unwrap();
    assert!(size() < before / 4, "{before} became {}", size());
    assert_eq!(store.released().unwrap(), 0);
    let left = held(&store);
    assert_eq!(left.len(), 180);
    assert_eq!(left[175], entries[175]);
}
