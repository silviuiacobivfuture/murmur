#![allow(clippy::unwrap_used, clippy::panic)]

use std::{fs, path::PathBuf};

use murmur_core::{Entry, MachineId, Range, Timestamp};
use murmur_store::{Batch, Shown, Store, StoreError};
use tempfile::TempDir;

const KEY: [u8; 32] = [7; 32];
const A: MachineId = MachineId([1; 32]);
const B: MachineId = MachineId([2; 32]);

fn place() -> (TempDir, PathBuf) {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("murmur.db");
    (folder, path)
}

fn entry(author: MachineId, sequence: u64, millis: u64) -> Entry {
    let body = format!("secret-body-{sequence}").into_bytes();
    Entry {
        author,
        sequence,
        timestamp: Timestamp { millis, counter: 0 },
        lasting: false,
        hash: *blake3::hash(&body).as_bytes(),
        signature: [9; 64],
        body,
    }
}

#[test]
fn everything_survives_a_restart() {
    let (_folder, path) = place();
    let store = Store::open(&path, &KEY).unwrap();
    store.append(&[entry(A, 1, 10), entry(A, 2, 30)]).unwrap();
    store.set_setting("name", b"laptop").unwrap();
    drop(store);

    let store = Store::open(&path, &KEY).unwrap();
    assert_eq!(store.versions().unwrap().seen(A), 2);
    assert_eq!(
        store.setting("name").unwrap().unwrap().as_slice(),
        b"laptop"
    );
    let all = Range {
        author: A,
        first: 1,
        last: u64::MAX,
    };
    assert_eq!(
        store.entries(all, 10).unwrap(),
        [entry(A, 1, 10), entry(A, 2, 30)]
    );
}

#[test]
fn duplicates_and_gaps_are_not_stored() {
    let (_folder, path) = place();
    let store = Store::open(&path, &KEY).unwrap();
    let batch = [entry(A, 1, 1), entry(A, 1, 1), entry(A, 3, 3)];
    assert_eq!(store.append(&batch).unwrap(), 1);
    assert_eq!(store.append(&[entry(A, 1, 1)]).unwrap(), 0);
    assert_eq!(store.timeline(None, 10).unwrap().len(), 1);
}

#[test]
fn timeline_merges_machines_and_pages_newest_first() {
    let (_folder, path) = place();
    let store = Store::open(&path, &KEY).unwrap();
    store
        .append(&[entry(A, 1, 10), entry(A, 2, 30), entry(B, 1, 20)])
        .unwrap();
    let times =
        |entries: Vec<Shown>| -> Vec<u64> { entries.iter().map(|shown| shown.at.millis).collect() };
    let first = store.timeline(None, 2).unwrap();
    let before = first.last().map(|shown| shown.at);
    assert_eq!(times(first), [30, 20]);
    assert_eq!(times(store.timeline(before, 2).unwrap()), [10]);
}

/// Every entry's position, newest first, read one page at a time.
fn pages(store: &Store, size: usize) -> Vec<(MachineId, u64, Timestamp)> {
    let mut all = Vec::new();
    let mut before = None;
    loop {
        let page = store.timeline(before, size).unwrap();
        let Some(last) = page.last() else {
            return all;
        };
        before = Some(last.at);
        all.extend(
            page.iter()
                .map(|s| (s.entry.author, s.entry.sequence, s.at)),
        );
    }
}

#[test]
fn pages_skip_nothing_when_times_are_equal() {
    let (_folder, path) = place();
    let store = Store::open(&path, &KEY).unwrap();
    let mut entries: Vec<_> = (1..=5).map(|n| entry(A, n, 10)).collect();
    entries.extend((1..=5).map(|n| entry(B, n, 10)));
    store.append(&entries).unwrap();
    for size in 1..=4 {
        let all = pages(&store, size);
        assert_eq!(all.len(), 10, "pages of {size}");
        for author in [A, B] {
            let own = all.iter().filter(|(by, ..)| *by == author);
            let order: Vec<_> = own.map(|(_, sequence, _)| *sequence).collect();
            assert_eq!(order, [5, 4, 3, 2, 1]);
        }
    }
    let (author, sequence, at) = pages(&store, 1)[3];
    let shown = store.shown(author, sequence).unwrap().unwrap();
    assert_eq!(shown.at, at);
    // What was signed stays as it was.
    assert_eq!(shown.entry, entry(author, sequence, 10));
}

#[test]
fn entries_from_the_future_are_shown_when_they_arrived() {
    let (_folder, path) = place();
    let store = Store::open(&path, &KEY).unwrap();
    let far = 4_000_000_000_000;
    let commit = |entries: &[Entry], present, pull_back| {
        let batch = Batch {
            entries,
            received: present,
            present: Some(present),
            pull_back,
            ..Batch::default()
        };
        store.commit(&batch).unwrap();
    };
    commit(&[entry(A, 1, 1_000), entry(B, 1, far)], 2_000, false);
    commit(&[entry(A, 2, 3_000)], 3_000, false);
    let order = |store: &Store| -> Vec<_> {
        let all = pages(store, 1).into_iter();
        all.map(|(author, sequence, at)| (author, sequence, at.millis))
            .collect()
    };
    let expected = [(A, 2, 3_000), (B, 1, 2_000), (A, 1, 1_000)];
    assert_eq!(order(&store), expected);

    // Stored while this machine's own clock was ahead, and corrected later.
    commit(&[entry(A, 3, far), entry(A, 4, far + 1)], far, false);
    commit(&[entry(A, 5, 5_000)], 5_000, true);
    let moved = [(A, 5, 5_000), (A, 4, 5_000), (A, 3, 5_000)];
    assert_eq!(order(&store), [&moved[..], &expected[..]].concat());
    assert!(store.newest().unwrap().unwrap().millis == 5_000);
}

#[test]
fn an_entry_without_its_body_leaves_only_the_history() {
    let (_folder, path) = place();
    let store = Store::open(&path, &KEY).unwrap();
    let entries: Vec<_> = (1..=5).map(|n| entry(A, n, 10)).collect();
    store.append(&entries).unwrap();
    let shorten = Batch {
        shorten: &[(A, 1), (A, 3), (A, 5), (A, 99)],
        ..Batch::default()
    };
    store.commit(&shorten).unwrap();
    // Twice does nothing more.
    store.commit(&shorten).unwrap();
    let mut short = entry(B, 1, 20);
    short.body.clear();
    store.append(&[short.clone()]).unwrap();
    drop(store);

    let store = Store::open(&path, &KEY).unwrap();
    let left: Vec<_> = pages(&store, 1).iter().map(|(_, n, _)| *n).collect();
    assert_eq!(left, [4, 2]);
    let versions = store.versions().unwrap();
    assert_eq!((versions.seen(A), versions.seen(B)), (5, 1));
    let all = |author| Range {
        author,
        first: 1,
        last: 9,
    };
    let kept = store.entries(all(A), 9).unwrap();
    for (kept, mut original) in kept.into_iter().zip(entries) {
        if original.sequence % 2 == 1 {
            original.body.clear();
        }
        assert_eq!(kept, original);
    }
    assert_eq!(store.entries(all(B), 9).unwrap(), [short]);
}

#[test]
fn nothing_readable_reaches_the_disk() {
    let (_folder, path) = place();
    let store = Store::open(&path, &KEY).unwrap();
    store.append(&[entry(A, 1, 1)]).unwrap();
    store.set_setting("name", b"secret-value").unwrap();
    drop(store);
    let raw = fs::read(&path).unwrap();
    for secret in [&b"secret-body"[..], b"secret-value"] {
        assert!(!raw.windows(secret.len()).any(|w| w == secret));
    }
}

#[test]
fn wrong_key_and_second_daemon_are_told_apart() {
    let (_folder, path) = place();
    let store = Store::open(&path, &KEY).unwrap();
    assert_eq!(Store::open(&path, &KEY).err(), Some(StoreError::InUse));
    drop(store);
    assert_eq!(
        Store::open(&path, &[8; 32]).err(),
        Some(StoreError::WrongKey)
    );
    assert!(Store::open(&path, &KEY).is_ok());
}

#[test]
fn data_in_another_format_is_refused_and_not_changed() {
    let (_folder, path) = place();
    let store = Store::open(&path, &KEY).unwrap();
    store.set_setting("internal.key_check", b"2").unwrap();
    drop(store);
    for _ in 0..2 {
        let refused = Store::open(&path, &KEY).err();
        assert_eq!(refused, Some(StoreError::OtherFormat));
    }
}

#[test]
fn a_file_that_is_not_ours_is_an_error_and_is_left_alone() {
    let (_folder, path) = place();
    fs::write(&path, b"holiday photos").unwrap();
    assert!(Store::open(&path, &KEY).is_err());
    assert_eq!(fs::read(&path).unwrap(), b"holiday photos");
}

#[cfg(unix)]
#[test]
fn the_file_is_private_to_the_user() {
    use std::os::unix::fs::PermissionsExt;
    let (_folder, path) = place();
    let _store = Store::open(&path, &KEY).unwrap();
    let mode = fs::metadata(&path).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
}

#[test]
fn a_few_entries_are_found_at_their_places_without_the_rest() {
    let (_folder, path) = place();
    let store = Store::open(&path, &KEY).unwrap();
    // The one of B has the time of another, so it gets a place of its own.
    store.append(&[entry(A, 1, 10), entry(A, 2, 20)]).unwrap();
    store.append(&[entry(B, 1, 10), entry(A, 3, 30)]).unwrap();
    let all = store.timeline(None, 10).unwrap();
    let signed = |millis| Some(Timestamp { millis, counter: 0 });
    let named = [
        (A, 1, signed(10)),
        (B, 1, signed(10)),
        (A, 3, None),
        (A, 9, None),
    ];
    let places = store.places(named).unwrap();
    let expected: Vec<Shown> = all
        .into_iter()
        .filter(|shown| shown.entry.sequence != 2)
        .collect();
    assert_eq!(places.len(), 3);
    let before = store.entries_read();
    assert_eq!(store.shown_at(&places).unwrap(), expected);
    assert_eq!(store.entries_read() - before, 3);
}
