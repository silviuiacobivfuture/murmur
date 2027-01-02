#![allow(clippy::unwrap_used, clippy::panic)]

use std::{
    fs,
    path::{Path, PathBuf},
};

use murmur_store::{Blobs, CHUNK, StoreError};

const KEY: [u8; 32] = [3; 32];

fn data(length: usize) -> Vec<u8> {
    (0..length).map(|i| (i * 31 % 251) as u8).collect()
}

#[test]
fn files_of_every_awkward_size_round_trip() {
    let folder = tempfile::tempdir().unwrap();
    let blobs = Blobs::open(folder.path(), &KEY).unwrap();
    for size in [0, 1, CHUNK - 1, CHUNK, CHUNK + 1, 3 * CHUNK] {
        let original = data(size);
        let (hash, length) = blobs.import(original.as_slice()).unwrap();
        assert_eq!(length, size as u64);
        let out = tempfile::tempdir().unwrap();
        let path = blobs.export(&hash, out.path(), "x.bin").unwrap();
        assert_eq!(fs::read(path).unwrap(), original, "{size}");
    }
    let names = fs::read_dir(folder.path()).unwrap();
    assert!(names.flatten().all(|f| f.path().extension().is_none()));
}

/// The only file among those received.
fn received(folder: &Path) -> PathBuf {
    let mut files = fs::read_dir(folder.join("received")).unwrap();
    files.next().unwrap().unwrap().path()
}

#[test]
fn a_damaged_download_starts_again() {
    let original = data(3 * CHUNK);
    let source = tempfile::tempdir().unwrap();
    let source = Blobs::open(source.path(), &[9; 32]).unwrap();
    let (hash, _) = source.import(original.as_slice()).unwrap();
    let folder = tempfile::tempdir().unwrap();
    let blobs = Blobs::open(folder.path(), &KEY).unwrap();
    let mut partial = blobs.receive(&hash).unwrap();
    partial.push(&original[..CHUNK]).unwrap();
    partial.push(&original[CHUNK..2 * CHUNK]).unwrap();
    drop(partial);
    // A page that a power cut kept from reaching the disk.
    let part = received(folder.path());
    let mut raw = fs::read(&part).unwrap();
    raw[5000..9000].fill(0);
    fs::write(&part, raw).unwrap();

    let continue_download = || {
        let mut partial = blobs.receive(&hash).unwrap();
        let offset = partial.offset();
        for chunk in original[offset as usize..].chunks(CHUNK) {
            partial.push(chunk).unwrap();
        }
        (offset, blobs.finish(&hash, partial))
    };
    let (offset, result) = continue_download();
    assert_eq!(offset, 2 * CHUNK as u64);
    assert!(matches!(result, Err(StoreError::Damaged(_))));
    assert_eq!(continue_download(), (0, Ok(())));
}

#[test]
fn imports_cut_off_by_a_crash_are_cleaned_up() {
    let folder = tempfile::tempdir().unwrap();
    let blobs = Blobs::open(folder.path(), &KEY).unwrap();
    let (hash, _) = blobs.import(&b"complete"[..]).unwrap();
    let left = folder.path().join("0123.new");
    fs::write(&left, "half").unwrap();
    let blobs = Blobs::open(folder.path(), &KEY).unwrap();
    assert!(!left.exists() && blobs.contains(&hash));
}

#[test]
fn an_interrupted_download_continues_where_it_stopped() {
    let original = data(3 * CHUNK + 10);
    let source = tempfile::tempdir().unwrap();
    let source = Blobs::open(source.path(), &[9; 32]).unwrap();
    let (hash, _) = source.import(original.as_slice()).unwrap();
    let folder = tempfile::tempdir().unwrap();

    let blobs = Blobs::open(folder.path(), &KEY).unwrap();
    let mut partial = blobs.receive(&hash).unwrap();
    let mut reader = source.read(&hash).unwrap();
    for _ in 0..2 {
        partial
            .push(&reader.next_chunk().unwrap().unwrap())
            .unwrap();
    }
    drop(partial);
    // A crash in the middle of writing the third chunk.
    let part = received(folder.path());
    let mut torn = fs::read(&part).unwrap();
    torn.extend([1; 100]);
    fs::write(&part, torn).unwrap();

    let blobs = Blobs::open(folder.path(), &KEY).unwrap();
    let mut partial = blobs.receive(&hash).unwrap();
    assert_eq!(partial.offset(), 2 * CHUNK as u64);
    reader.seek(partial.offset()).unwrap();
    while let Some(chunk) = reader.next_chunk().unwrap() {
        partial.push(&chunk).unwrap();
    }
    blobs.finish(&hash, partial).unwrap();
    let out = tempfile::tempdir().unwrap();
    let path = blobs.export(&hash, out.path(), "x").unwrap();
    assert_eq!(fs::read(path).unwrap(), original);
}

#[test]
fn chunks_come_in_any_order_and_the_holes_are_known_after_a_restart() {
    let original = data(5 * CHUNK + 10);
    let hash = *blake3::hash(&original).as_bytes();
    let chunks: Vec<_> = original.chunks(CHUNK).collect();
    let folder = tempfile::tempdir().unwrap();
    let blobs = Blobs::open(folder.path(), &KEY).unwrap();
    let mut partial = blobs.receive(&hash).unwrap();
    for number in [0, 3] {
        partial.put(number, chunks[number as usize]).unwrap();
    }
    assert_eq!(partial.missing(6), [1..3, 4..6]);
    assert_eq!(partial.offset(), CHUNK as u64);
    drop(partial);

    let blobs = Blobs::open(folder.path(), &KEY).unwrap();
    let mut partial = blobs.receive(&hash).unwrap();
    assert_eq!(partial.missing(6), [1..3, 4..6]);
    for number in [5, 2, 4, 1] {
        partial.put(number, chunks[number as usize]).unwrap();
    }
    assert!(partial.missing(6).is_empty());
    blobs.finish(&hash, partial).unwrap();
    let out = tempfile::tempdir().unwrap();
    let path = blobs.export(&hash, out.path(), "x").unwrap();
    assert_eq!(fs::read(path).unwrap(), original);
}

#[test]
fn a_file_with_a_hole_or_two_chunks_in_each_others_place_is_refused() {
    let original = data(3 * CHUNK);
    let hash = *blake3::hash(&original).as_bytes();
    let chunks: Vec<_> = original.chunks(CHUNK).collect();
    for order in [&[0, 2][..], &[1, 0, 2]] {
        let folder = tempfile::tempdir().unwrap();
        let blobs = Blobs::open(folder.path(), &KEY).unwrap();
        let mut partial = blobs.receive(&hash).unwrap();
        for (at, &number) in order.iter().enumerate() {
            // The first case leaves a hole, the second one writes each where it is not.
            let place = if order.len() == 2 { number } else { at };
            partial.put(place as u64, chunks[number]).unwrap();
        }
        let result = blobs.finish(&hash, partial);
        assert!(matches!(result, Err(StoreError::Damaged(_))), "{order:?}");
        assert!(!blobs.contains(&hash));
    }
}

#[test]
fn wrong_contents_are_refused_and_removed() {
    let folder = tempfile::tempdir().unwrap();
    let blobs = Blobs::open(folder.path(), &KEY).unwrap();
    let mut partial = blobs.receive(&[5; 32]).unwrap();
    partial.push(b"not what was promised").unwrap();
    assert!(partial.push(b"after a short chunk").is_err());
    let result = blobs.finish(&[5; 32], partial);
    assert!(matches!(result, Err(StoreError::Damaged(_))));
    assert!(!blobs.contains(&[5; 32]));
    let received = folder.path().join("received");
    assert_eq!(fs::read_dir(received).unwrap().count(), 0);
}

#[test]
fn exports_never_replace_or_leave_the_folder() {
    let folder = tempfile::tempdir().unwrap();
    let blobs = Blobs::open(folder.path(), &KEY).unwrap();
    let (hash, _) = blobs.import(&b"new"[..]).unwrap();
    let out = tempfile::tempdir().unwrap();
    fs::write(out.path().join("a.tar.gz"), "old").unwrap();
    let first = blobs.export(&hash, out.path(), "../a.tar.gz").unwrap();
    assert_eq!(first, out.path().join("a.tar (1).gz"));
    assert_eq!(fs::read(out.path().join("a.tar.gz")).unwrap(), b"old");
}

#[test]
fn stored_files_are_unreadable_and_tamper_evident() {
    let folder = tempfile::tempdir().unwrap();
    let blobs = Blobs::open(folder.path(), &KEY).unwrap();
    let (hash, _) = blobs.import(&b"private words"[..]).unwrap();
    let mut files = fs::read_dir(folder.path()).unwrap().flatten();
    let path = files.find(|file| file.path().is_file()).unwrap().path();
    let mut raw = fs::read(&path).unwrap();
    assert!(!raw.windows(7).any(|w| w == b"private"));
    *raw.last_mut().unwrap() ^= 1;
    fs::write(&path, raw).unwrap();
    let out = tempfile::tempdir().unwrap();
    assert!(blobs.export(&hash, out.path(), "x").is_err());
    assert_eq!(fs::read_dir(out.path()).unwrap().count(), 0);
}
