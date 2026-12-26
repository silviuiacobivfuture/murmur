#![allow(clippy::unwrap_used, clippy::panic)]

use std::{fs, path::Path};

use murmur_store::{Blobs, CHUNK, Hash, StoreError, folder_size};
use tempfile::TempDir;

fn blobs() -> (TempDir, Blobs) {
    let folder = tempfile::tempdir().unwrap();
    let blobs = Blobs::open(folder.path(), &[3; 32]).unwrap();
    (folder, blobs)
}

/// Everything in a folder, with contents.
fn tree(folder: &Path) -> Vec<(String, Option<Vec<u8>>)> {
    let mut all = Vec::new();
    let mut open = vec![folder.to_owned()];
    while let Some(next) = open.pop() {
        for entry in fs::read_dir(next).unwrap() {
            let path = entry.unwrap().path();
            let name = path.strip_prefix(folder).unwrap();
            let name = name.to_str().unwrap().replace('\\', "/");
            if path.is_dir() {
                open.push(path);
                all.push((name, None));
            } else {
                all.push((name, Some(fs::read(path).unwrap())));
            }
        }
    }
    all.sort();
    all
}

fn project() -> TempDir {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    fs::create_dir_all(root.join("src/deep/er")).unwrap();
    fs::create_dir_all(root.join(".git")).unwrap();
    fs::create_dir(root.join("empty")).unwrap();
    fs::write(root.join(".git/HEAD"), "ref").unwrap();
    fs::write(root.join("src/deep/er/é x.txt"), "ü").unwrap();
    fs::write(root.join("src/none"), "").unwrap();
    fs::write(root.join("large"), vec![7; 2 * CHUNK + 5]).unwrap();
    let long = "n".repeat(120);
    fs::create_dir(root.join(&long)).unwrap();
    fs::write(root.join(&long).join(&long), "long").unwrap();
    temp
}

#[test]
fn a_folder_arrives_as_it_was() {
    let project = project();
    let (_keep, blobs) = blobs();
    let packed = blobs.import_folder(project.path()).unwrap();
    assert_eq!(packed.left_out, 0);
    assert!(packed.size > folder_size(project.path()).unwrap());
    // The same contents are stored only once.
    assert_eq!(blobs.import_folder(project.path()).unwrap(), packed);
    let out = tempfile::tempdir().unwrap();
    for name in ["project", "project (1)"] {
        let path = blobs
            .export_folder(&packed.hash, out.path(), "project")
            .unwrap();
        assert_eq!(path, out.path().join(name));
        assert_eq!(tree(&path), tree(project.path()));
    }
    assert_eq!(fs::read_dir(out.path()).unwrap().count(), 2);
}

#[cfg(unix)]
#[test]
fn programs_and_links_survive_but_nothing_leads_out() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let project = project();
    let root = project.path();
    let run = root.join("run.sh");
    fs::write(&run, "#!/bin/sh").unwrap();
    fs::set_permissions(&run, fs::Permissions::from_mode(0o4755)).unwrap();
    symlink("../run.sh", root.join("src/run")).unwrap();
    symlink("src/deep", root.join("deep")).unwrap();
    for (name, target) in [("a", "/etc/passwd"), ("b", ".."), ("c", "src/../../x")] {
        symlink(target, root.join(name)).unwrap();
    }
    let (_keep, blobs) = blobs();
    let packed = blobs.import_folder(root).unwrap();
    assert_eq!(packed.left_out, 3);
    let out = tempfile::tempdir().unwrap();
    let path = blobs.export_folder(&packed.hash, out.path(), "p").unwrap();
    let mode = fs::metadata(path.join("run.sh"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o7100, 0o100);
    assert_eq!(
        fs::read_to_string(path.join("src/run")).unwrap(),
        "#!/bin/sh"
    );
    assert!(path.join("deep/er").is_dir());
    assert!(fs::symlink_metadata(path.join("a")).is_err());
}

enum Evil<'a> {
    File(&'a str),
    Link(&'a str, &'a str),
}

/// An archive that no murmur makes, but that another program could send.
fn stored(blobs: &Blobs, entries: &[Evil<'_>]) -> Hash {
    let mut archive = Vec::new();
    for entry in entries {
        let mut header = tar::Header::new_gnu();
        let (name, content) = match entry {
            Evil::File(name) => (name, "evil"),
            Evil::Link(name, target) => {
                header.set_entry_type(tar::EntryType::Symlink);
                header.set_link_name_literal(target).unwrap();
                (name, "")
            }
        };
        // `set_path` would refuse some of these names.
        header.as_old_mut().name[..name.len()].copy_from_slice(name.as_bytes());
        header.set_size(content.len() as u64);
        header.set_mode(0o777);
        header.set_cksum();
        archive.extend_from_slice(header.as_bytes());
        if !content.is_empty() {
            archive.extend_from_slice(content.as_bytes());
            archive.resize(archive.len().next_multiple_of(512), 0);
        }
    }
    archive.extend_from_slice(&[0; 1024]);
    blobs.import(archive.as_slice()).unwrap().0
}

/// Also when links are used to get out step by step.
#[test]
fn a_hostile_folder_writes_nothing_outside() {
    use Evil::{File, Link};
    let (_keep, blobs) = blobs();
    let cases: [&[Evil<'_>]; 7] = [
        &[File("../evil")],
        &[File("a/../../evil")],
        &[Link("l", ".."), File("l/evil")],
        &[Link("l", "/tmp"), File("l/evil")],
        &[Link("b", "."), Link("l", "b/../.."), File("l/evil")],
        &[
            File("d/x"),
            Link("d/e", ".."),
            Link("d/e/f", "../.."),
            File("d/e/f/evil"),
        ],
        &[Link("a", "."), Link("a/b", "../c"), File("ok")],
    ];
    for (number, case) in cases.iter().enumerate() {
        let hash = stored(&blobs, case);
        let above = tempfile::tempdir().unwrap();
        let folder = above.path().join("in");
        fs::create_dir(&folder).unwrap();
        let unpacked = blobs.export_folder(&hash, &folder, "x");
        let around: Vec<_> = fs::read_dir(above.path()).unwrap().collect();
        assert_eq!(around.len(), 1, "{number}");
        match unpacked {
            Err(StoreError::Damaged(_)) => {
                assert_eq!(fs::read_dir(&folder).unwrap().count(), 0, "{number}");
            }
            Err(error) => panic!("{number}: {error:?}"),
            Ok(path) => {
                assert_eq!(fs::read_dir(&folder).unwrap().count(), 1, "{number}");
                let root = fs::canonicalize(&path).unwrap();
                for (name, _) in tree_without_links(&path) {
                    let real = fs::canonicalize(path.join(&name)).unwrap();
                    assert!(real.starts_with(&root), "{number}: {name}");
                }
            }
        }
    }
}

fn tree_without_links(folder: &Path) -> Vec<(String, bool)> {
    let entries = fs::read_dir(folder).unwrap().flatten();
    let entry = |entry: fs::DirEntry| {
        let name = entry.file_name().into_string().unwrap();
        (name, entry.path().exists())
    };
    entries.map(entry).filter(|(_, exists)| *exists).collect()
}

#[test]
fn something_that_is_no_folder_is_not_unpacked() {
    let (_keep, blobs) = blobs();
    let (hash, _) = blobs.import([9_u8; 2000].as_slice()).unwrap();
    let out = tempfile::tempdir().unwrap();
    let unpacked = blobs.export_folder(&hash, out.path(), "x");
    assert!(
        matches!(unpacked, Err(StoreError::Damaged(_))),
        "{unpacked:?}"
    );
    assert_eq!(fs::read_dir(out.path()).unwrap().count(), 0);
}
