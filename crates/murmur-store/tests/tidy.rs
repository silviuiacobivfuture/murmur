//! Files that nothing needs any more.
#![allow(clippy::unwrap_used, clippy::panic)]

use std::{
    collections::HashSet,
    fs,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    thread::sleep,
    time::{Duration, SystemTime},
};

use murmur_store::{Blobs, Hash, Limits, Space};

const KEY: [u8; 32] = [3; 32];
const DAY: Duration = Duration::from_secs(24 * 60 * 60);

fn in_days(days: u32) -> SystemTime {
    SystemTime::now() + DAY * days
}

fn receive(blobs: &Blobs, data: &[u8]) -> Hash {
    let hash = *blake3::hash(data).as_bytes();
    let mut partial = blobs.receive(&hash).unwrap();
    partial.push(data).unwrap();
    blobs.finish(&hash, partial).unwrap();
    // Files are ordered by the time they arrived.
    sleep(Duration::from_millis(15));
    hash
}

#[test]
fn only_what_nothing_mentions_is_deleted_and_not_at_once() {
    let folder = tempfile::tempdir().unwrap();
    let blobs = Blobs::open(folder.path(), &KEY).unwrap();
    let (used, _) = blobs.import(&b"used"[..]).unwrap();
    let (unused, _) = blobs.import(&b"unused"[..]).unwrap();
    let received = receive(&blobs, b"received");
    let old = receive(&blobs, b"old");
    let mentioned = HashSet::from([used, received]);
    let nothing = HashSet::new();

    // An entry that mentions it may be about to be written.
    let tidied = blobs.clean(&mentioned, &nothing, in_days(0)).unwrap();
    assert_eq!(tidied.files, 0);
    let tidied = blobs.clean(&mentioned, &nothing, in_days(2)).unwrap();
    assert_eq!(tidied.files, 2);
    assert!(tidied.bytes > 0);
    assert!(blobs.contains(&used) && blobs.contains(&received));
    assert!(!blobs.contains(&unused) && !blobs.contains(&old));
}

#[test]
fn unfinished_files_are_given_up_after_a_week() {
    let folder = tempfile::tempdir().unwrap();
    let blobs = Blobs::open(folder.path(), &KEY).unwrap();
    let [wanted, active] = [[1; 32], [2; 32]];
    for hash in [wanted, active] {
        blobs.receive(&hash).unwrap().push(b"half").unwrap();
    }
    let left = folder.path().join("0123.new");
    fs::write(&left, "half").unwrap();
    let mentioned = HashSet::from([wanted, active]);
    let nothing = HashSet::new();
    let going_on = blobs.reserve(&active, 10, &nothing).unwrap();

    blobs.clean(&mentioned, &nothing, in_days(6)).unwrap();
    assert!(!left.exists());
    let parts = || {
        fs::read_dir(folder.path().join("received"))
            .unwrap()
            .count()
    };
    assert_eq!(parts(), 2);
    blobs.clean(&mentioned, &nothing, in_days(8)).unwrap();
    assert_eq!(parts(), 1);
    drop(going_on);
    blobs.clean(&mentioned, &nothing, in_days(8)).unwrap();
    assert_eq!(parts(), 0);
}

#[test]
fn a_low_disk_and_the_limit_evict_the_oldest_but_never_needed_files() {
    let folder = tempfile::tempdir().unwrap();
    let free = Arc::new(AtomicU64::new(u64::MAX / 2));
    let measured = free.clone();
    let limits = Limits { received: 2500 };
    let blobs = Blobs::with_limits(folder.path(), &KEY, limits).unwrap();
    let blobs = blobs.measure_with(move || {
        Ok(Space {
            free: measured.load(Ordering::Relaxed),
            total: 1_000_000,
        })
    });
    let own = blobs.import(vec![9; 4000].as_slice()).unwrap().0;
    let [a, b, c] = [1, 2, 3].map(|n| receive(&blobs, &[n; 1000]));
    let mentioned = HashSet::from([own, a, b, c]);
    let needed = HashSet::from([a]);

    let tidied = blobs.clean(&mentioned, &needed, in_days(0)).unwrap();
    assert_eq!(tidied.files, 1);
    assert!(blobs.contains(&a) && !blobs.contains(&b) && blobs.contains(&c));
    assert!(blobs.was_evicted(&b));

    // A twentieth of the disk is missing by 500 bytes.
    free.store(49_500, Ordering::Relaxed);
    blobs.clean(&mentioned, &needed, in_days(0)).unwrap();
    assert!(blobs.contains(&own) && blobs.contains(&a) && !blobs.contains(&c));
}

#[test]
fn a_marker_of_an_evicted_file_goes_with_its_last_mention() {
    let folder = tempfile::tempdir().unwrap();
    let limits = Limits { received: 0 };
    let blobs = Blobs::with_limits(folder.path(), &KEY, limits).unwrap();
    let hash = receive(&blobs, b"x");
    let (mentioned, nothing) = (HashSet::from([hash]), HashSet::new());
    blobs.clean(&mentioned, &nothing, in_days(0)).unwrap();
    blobs.clean(&mentioned, &nothing, in_days(30)).unwrap();
    assert!(blobs.was_evicted(&hash));
    blobs.clean(&nothing, &nothing, in_days(30)).unwrap();
    assert!(!blobs.was_evicted(&hash));
}
