//! The limit on received files.
#![allow(clippy::unwrap_used, clippy::panic)]

use std::{collections::HashSet, thread::sleep, time::Duration};

use murmur_store::{AUTOMATIC_DOWNLOADS, Blobs, Hash, Limits, Refusal, Space, StoreError};
use tempfile::TempDir;

const KEY: [u8; 32] = [3; 32];
const SIZE: u64 = 1000;

/// Room for three files of `SIZE`, with their overhead.
fn small() -> (TempDir, Blobs) {
    let folder = tempfile::tempdir().unwrap();
    let limits = Limits { received: 3300 };
    let blobs = Blobs::with_limits(folder.path(), &KEY, limits).unwrap();
    let plenty = Space {
        free: 1 << 40,
        total: 1 << 41,
    };
    (folder, blobs.measure_with(move || Ok(plenty)))
}

fn contents(n: u8) -> (Hash, Vec<u8>) {
    let data = vec![n; SIZE as usize];
    let folder = tempfile::tempdir().unwrap();
    let blobs = Blobs::open(folder.path(), &KEY).unwrap();
    (blobs.import(data.as_slice()).unwrap().0, data)
}

fn download(blobs: &Blobs, n: u8) -> Hash {
    let (hash, data) = contents(n);
    let mut partial = blobs.receive(&hash).unwrap();
    partial.push(&data).unwrap();
    blobs.finish(&hash, partial).unwrap();
    // Files are ordered by the time they arrived.
    sleep(Duration::from_millis(15));
    hash
}

#[test]
fn the_oldest_received_file_makes_room_and_can_come_back() {
    let (_folder, blobs) = small();
    let (own, _) = blobs.import(vec![9; 5000].as_slice()).unwrap();
    let [a, b, c] = [1, 2, 3].map(|n| download(&blobs, n));
    let (d, _) = contents(4);

    // The oldest is still needed, so the next one goes.
    let keep = HashSet::from([a]);
    let space = blobs.reserve_automatic(&d, SIZE, &keep).unwrap();
    assert!(space.is_ok());
    assert!(blobs.contains(&a) && blobs.contains(&c) && blobs.contains(&own));
    assert!(!blobs.contains(&b) && blobs.was_evicted(&b));
    drop(space);
    download(&blobs, 4);

    // Asked for again, it returns, and is no longer marked.
    let space = blobs.reserve(&b, SIZE, &keep).unwrap();
    download(&blobs, 2);
    drop(space);
    assert!(blobs.contains(&b) && !blobs.was_evicted(&b));
    assert!(blobs.contains(&a) && !blobs.contains(&c));
}

#[test]
fn an_automatic_download_never_exceeds_the_limit() {
    let (_folder, blobs) = small();
    let all: HashSet<_> = [1, 2, 3].map(|n| download(&blobs, n)).into();
    let (d, _) = contents(4);
    let refused = blobs.reserve_automatic(&d, SIZE, &all).unwrap();
    assert_eq!(refused.err(), Some(Refusal::NoSpace));
    let nothing = HashSet::new();
    let huge = blobs.reserve_automatic(&d, 4000, &nothing).unwrap();
    assert_eq!(huge.err(), Some(Refusal::NoSpace));
    assert!(all.iter().all(|hash| blobs.contains(hash)));
    // Someone who asks for a file gets it all the same.
    assert!(blobs.reserve(&d, SIZE, &all).is_ok());
}

#[test]
fn downloads_that_have_not_finished_count_too() {
    let (_folder, blobs) = small();
    let nothing = HashSet::new();
    let [a, b] = [1, 2].map(|n| contents(n).0);
    let first = blobs.reserve_automatic(&a, 2000, &nothing).unwrap();
    assert!(first.is_ok());
    let second = blobs.reserve_automatic(&b, 2000, &nothing).unwrap();
    assert_eq!(second.err(), Some(Refusal::NoSpace));
    drop(first);
    assert!(blobs.reserve_automatic(&b, 2000, &nothing).unwrap().is_ok());

    let several: Vec<_> = (10..)
        .map(|n| blobs.reserve_automatic(&[n; 32], 1, &nothing).unwrap())
        .take_while(Result::is_ok)
        .collect();
    assert_eq!(several.len(), AUTOMATIC_DOWNLOADS);
}

#[test]
fn enough_of_the_disk_stays_free() {
    let folder = tempfile::tempdir().unwrap();
    // A small disk, of which a twentieth is kept.
    let blobs = Blobs::open(folder.path(), &KEY).unwrap();
    let blobs = blobs.measure_with(|| {
        Ok(Space {
            free: 10_000,
            total: 100_000,
        })
    });
    let (hash, nothing) = ([1; 32], HashSet::new());
    let reserve = |size| {
        blobs
            .reserve_automatic(&hash, size, &nothing)
            .unwrap()
            .err()
    };
    assert_eq!(reserve(5_001), Some(Refusal::NoSpace));
    assert_eq!(reserve(5_000), None);
    assert!(blobs.reserve(&hash, 10_000, &nothing).is_ok());
    let full = blobs.reserve(&hash, 10_001, &nothing);
    assert_eq!(full.err(), Some(StoreError::DiskFull));
    assert!(blobs.has_space(9_000).unwrap() && !blobs.has_space(9_500).unwrap());
}
