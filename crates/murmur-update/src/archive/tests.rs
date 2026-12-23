use std::{fs, io::Write};

use flate2::{Compression, write::GzEncoder};
use tar::{EntryType, Header};
use zip::write::SimpleFileOptions;

use super::*;

const ENTRY: &str = "murmur-x/murmur";

/// Writes names as given, which the tar crate would refuse to do.
fn tar(entries: &[(&str, EntryType, &[u8])]) -> Vec<u8> {
    let mut builder = tar::Builder::new(GzEncoder::new(Vec::new(), Compression::fast()));
    for (name, kind, data) in entries {
        let mut header = Header::new_ustar();
        header.as_mut_bytes()[..name.len()].copy_from_slice(name.as_bytes());
        header.set_entry_type(*kind);
        header.set_mode(0o644);
        if kind.is_file() {
            header.set_size(data.len() as u64);
        } else {
            header.set_size(0);
            header.set_link_name("/etc/passwd").unwrap();
        }
        header.set_cksum();
        let data = if kind.is_file() { *data } else { &[] };
        builder.append(&header, data).unwrap();
    }
    builder.into_inner().unwrap().finish().unwrap()
}

fn unpack_tar(bytes: &[u8], limit: u64) -> (Result<(), UpdateError>, tempfile::TempDir) {
    let folder = tempfile::tempdir().unwrap();
    let archive = folder.path().join("archive");
    fs::write(&archive, bytes).unwrap();
    let to = folder.path().join("out/new");
    fs::create_dir(folder.path().join("out")).unwrap();
    (from_tar(&archive, ENTRY, limit, &to), folder)
}

#[test]
fn only_the_program_is_unpacked() {
    let bytes = tar(&[
        ("../../escaped", EntryType::Regular, b"bad"),
        ("/tmp/murmur-update-escaped", EntryType::Regular, b"bad"),
        ("murmur-x/link", EntryType::Symlink, b""),
        (ENTRY, EntryType::Regular, b"program"),
    ]);
    let (result, folder) = unpack_tar(&bytes, 100);
    assert_eq!(result, Ok(()));
    let names: Vec<_> = fs::read_dir(folder.path().join("out"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(names, ["new"]);
    assert_eq!(fs::read(folder.path().join("out/new")).unwrap(), b"program");
    assert!(!folder.path().parent().unwrap().join("escaped").exists());
    assert!(!Path::new("/tmp/murmur-update-escaped").exists());
}

#[test]
fn links_missing_and_damaged_programs_are_refused() {
    for kind in [EntryType::Symlink, EntryType::Link, EntryType::Directory] {
        let (result, _folder) = unpack_tar(&tar(&[(ENTRY, kind, b"")]), 100);
        assert!(matches!(result, Err(UpdateError::Archive(_))), "{kind:?}");
    }
    let good = tar(&[(ENTRY, EntryType::Regular, &[7; 5000])]);
    let other = tar(&[("./murmur-x/murmur", EntryType::Regular, b"x")]);
    for bytes in [&good[..good.len() / 2], b"not an archive", b"", &other] {
        let (result, _folder) = unpack_tar(bytes, 100_000);
        assert!(matches!(result, Err(UpdateError::Archive(_))), "{result:?}");
    }
}

#[test]
fn a_small_archive_cannot_fill_the_disk() {
    let (result, _folder) = unpack_tar(&tar(&[(ENTRY, EntryType::Regular, &[0; 100_000])]), 99_999);
    assert!(matches!(result, Err(UpdateError::TooLarge { .. })));
    // Neither can an entry that is only skipped.
    let huge = vec![0; 17 * 1024 * 1024];
    let bytes = tar(&[
        ("other", EntryType::Regular, &huge),
        (ENTRY, EntryType::Regular, b"program"),
    ]);
    let (result, _folder) = unpack_tar(&bytes, 100);
    assert!(matches!(result, Err(UpdateError::Archive(_))), "{result:?}");
}

#[test]
fn zip_files_follow_the_same_rules() {
    let folder = tempfile::tempdir().unwrap();
    let archive = folder.path().join("archive.zip");
    let mut zip = zip::ZipWriter::new(File::create(&archive).unwrap());
    let options = SimpleFileOptions::default();
    zip.start_file("../escaped", options).unwrap();
    zip.write_all(b"bad").unwrap();
    zip.start_file("murmur-x/murmur.exe", options).unwrap();
    zip.write_all(b"program").unwrap();
    zip.add_symlink("murmur-x/link.exe", "/etc/passwd", options)
        .unwrap();
    zip.finish().unwrap();

    let out = folder.path().join("new");
    assert_eq!(from_zip(&archive, "murmur-x/murmur.exe", 7, &out), Ok(()));
    assert_eq!(fs::read(&out).unwrap(), b"program");
    let try_entry = |entry: &str, limit, name: &str| {
        from_zip(&archive, entry, limit, &folder.path().join(name)).unwrap_err()
    };
    let large = try_entry("murmur-x/murmur.exe", 6, "a");
    assert!(matches!(large, UpdateError::TooLarge { .. }));
    for entry in ["murmur-x/link.exe", "murmur-x/none.exe"] {
        let error = try_entry(entry, 100, "b");
        assert!(matches!(error, UpdateError::Archive(_)), "{error:?}");
    }
    fs::write(&archive, b"not a zip").unwrap();
    let error = try_entry("murmur-x/murmur.exe", 100, "c");
    assert!(matches!(error, UpdateError::Archive(_)));
}
