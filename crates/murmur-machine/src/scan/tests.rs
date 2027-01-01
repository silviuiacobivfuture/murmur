#![allow(clippy::unwrap_used, clippy::panic)]

use std::{
    fs,
    path::Path,
    time::{Duration, Instant},
};

use murmur_proto::{DiskScan, Found, GroupKind, Part};

use super::{Problem, Scans, kinds::Kinds, tree};

fn now() -> u64 {
    7
}

fn write(path: &Path, size: usize) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, vec![1_u8; size]).unwrap();
}

fn end(scans: &Scans) -> DiskScan {
    let end = Instant::now() + Duration::from_secs(60);
    while scans.is_running() {
        assert!(Instant::now() < end, "the scan did not end");
        std::thread::sleep(Duration::from_millis(5));
    }
    scans.show(None, &[], 2).unwrap()
}

fn scan(folder: &Path) -> (Scans, Found) {
    let scans = Scans::default();
    let place = folder.to_str().unwrap();
    scans.start(Some(place), Vec::new(), now).unwrap();
    let found = end(&scans).found.unwrap();
    (scans, found)
}

fn part<'a>(part: &'a Part, name: &str) -> &'a Part {
    let found = part.parts.iter().find(|part| part.name == name);
    found.unwrap_or_else(|| panic!("no {name} in {part:?}"))
}

#[cfg(unix)]
#[test]
fn hard_links_count_once_and_links_are_not_followed() {
    use std::os::unix::fs::symlink;
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path();
    let elsewhere = tempfile::tempdir().unwrap();
    write(&elsewhere.path().join("huge"), 3_000_000);
    write(&root.join("a/film"), 1_000_000);
    write(&root.join("b/small"), 10_000);
    fs::hard_link(root.join("a/film"), root.join("b/same")).unwrap();
    symlink(elsewhere.path(), root.join("b/away")).unwrap();
    // A ring would never end.
    symlink(root, root.join("a/ring")).unwrap();
    let (_, found) = scan(root);
    assert_eq!(found.part.files, 4, "{found:?}");
    assert!(
        (1_000_000..1_200_000).contains(&found.part.size),
        "{found:?}"
    );
    assert_eq!(found.used, None);
    assert_eq!(found.at, 7);
}

/// As `du` counts, which is on every Linux.
#[cfg(target_os = "linux")]
#[test]
fn sizes_are_those_of_du() {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path();
    for number in 0..300 {
        write(&root.join(format!("{}/{number}", number % 7)), number * 97);
    }
    // One with a hole takes less space than it is long.
    let holes = fs::File::create(root.join("holes")).unwrap();
    holes.set_len(50_000_000).unwrap();
    let (_, found) = scan(root);
    let said = std::process::Command::new("du")
        .arg("-sB1")
        .arg(root)
        .output();
    let said = String::from_utf8(said.unwrap().stdout).unwrap();
    let size: u64 = said.split_whitespace().next().unwrap().parse().unwrap();
    assert_eq!(found.part.size, size);
}

#[cfg(unix)]
#[test]
fn folders_that_cannot_be_read_are_counted_and_named() {
    use std::os::unix::fs::PermissionsExt;
    let folder = tempfile::tempdir().unwrap();
    let locked = folder.path().join("in/locked");
    write(&locked.join("secret"), 1000);
    let rights = |mode| fs::set_permissions(&locked, fs::Permissions::from_mode(mode)).unwrap();
    rights(0o000);
    let is_root = fs::read_dir(&locked).is_ok();
    let (_, found) = scan(folder.path());
    rights(0o700);
    if is_root {
        return;
    }
    assert_eq!(found.unreadable, 1);
    assert_eq!(found.unreadable_places, ["in/locked"]);
    assert!(part(part(&found.part, "in"), "locked").unreadable);
}

#[test]
fn a_result_is_shown_level_by_level() {
    let folder = tempfile::tempdir().unwrap();
    write(&folder.path().join("one/two/three/file"), 5000);
    write(&folder.path().join("one/other"), 9000);
    let (scans, found) = scan(folder.path());
    let two = part(part(&found.part, "one"), "two");
    assert!(two.more && two.parts.is_empty(), "{two:?}");
    let under = ["one".to_owned(), "two".to_owned()];
    let below = scans.show(None, &under, 9).unwrap().found.unwrap().part;
    assert_eq!(below.name, "two");
    assert!(part(part(&below, "three"), "file").is_file);
    let wrong = ["one".to_owned(), "nobody".to_owned()];
    assert_eq!(scans.show(None, &wrong, 1), Err(Problem::NoResult));
    // A place without a result is not an error: its scan may still run.
    assert!(
        scans
            .show(Some("/nowhere"), &[], 1)
            .unwrap()
            .found
            .is_none()
    );
}

#[test]
fn an_answer_has_the_largest_of_many_parts() {
    let inner = |number: u64| Part {
        name: number.to_string(),
        size: number,
        ..Part::default()
    };
    let mut root = Part {
        parts: (0..3000).map(inner).collect(),
        ..Part::default()
    };
    tree::narrow(&mut root.parts, 3000);
    let cut = tree::cut(&root, 1);
    assert_eq!(cut.parts.len(), murmur_proto::MAX_PARTS);
    assert_eq!(cut.parts[0].size, 2999);
    assert!(cut.more);
    assert_eq!(tree::prune(&mut root, 2990), 11);
}

#[test]
fn only_one_scan_runs_and_it_can_be_stopped() {
    let folder = tempfile::tempdir().unwrap();
    for number in 0..5000 {
        write(&folder.path().join(format!("{}/{number}", number % 50)), 1);
    }
    let place = folder.path().to_str();
    // On a slow computer one can end before the next line.
    let stopped = (0..50).find_map(|_| {
        let scans = Scans::default();
        scans.start(place, Vec::new(), now).unwrap();
        let second = scans.start(place, Vec::new(), now);
        (scans.stop() && second == Err(Problem::Running)).then_some(scans)
    });
    let scans = stopped.expect("no second scan was refused");
    let after = end(&scans);
    assert_eq!((after.running, after.found), (None, None));
    // The next one works again.
    scans.start(place, Vec::new(), now).unwrap();
    assert_eq!(end(&scans).found.unwrap().part.files, 5000);
}

#[test]
fn a_scan_needs_a_folder_on_a_disk_of_this_machine() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("file");
    write(&file, 1);
    let start = |place: &str| Scans::default().start(Some(place), Vec::new(), now);
    for place in [
        "relative",
        "//server/share",
        "\\\\server\\share",
        "/nobody/here",
    ] {
        assert_eq!(start(place), Err(Problem::NoFolder), "{place}");
    }
    assert_eq!(start(file.to_str().unwrap()), Err(Problem::NoFolder));
    if cfg!(target_os = "linux") {
        assert_eq!(start("/proc"), Err(Problem::NotHere));
        assert_eq!(start("/sys/kernel"), Err(Problem::NotHere));
    }
}

#[test]
fn known_things_are_grouped_and_never_counted_twice() {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path();
    write(&root.join("app/target/CACHEDIR.TAG"), 10);
    write(&root.join("app/target/debug/node_modules/x"), 60_000);
    write(&root.join("web/node_modules/y"), 30_000);
    write(&root.join("mine/data"), 20_000);
    let scans = Scans::default();
    let own = vec![root.canonicalize().unwrap().join("mine")];
    scans.start(root.to_str(), own, now).unwrap();
    let found = end(&scans).found.unwrap();
    let kinds: Vec<_> = found
        .groups
        .iter()
        .map(|group| (group.kind, group.count))
        .collect();
    let expected = [
        (GroupKind::Builds, 1),
        (GroupKind::Libraries, 1),
        (GroupKind::Murmur, 1),
    ];
    assert_eq!(kinds, expected, "{:?}", found.groups);
    let largest = &found.groups[0].largest[0].0;
    assert_eq!(Path::new(largest), Path::new("app").join("target"));
}

#[test]
fn places_are_known_on_every_system() {
    let kinds = Kinds::new(Vec::new());
    let of = |path: &str| kinds.of(Path::new(path), |_| false);
    assert_eq!(of("/home/ann/Downloads"), Some(GroupKind::Downloads));
    assert_eq!(of("/Users/ann/.Trash"), Some(GroupKind::Trash));
    assert_eq!(of("/home/ann/code/Downloads"), None);
    assert_eq!(of("/var/lib/docker"), Some(GroupKind::Containers));
    if !cfg!(windows) {
        assert_eq!(
            of("/System/Volumes/Data/Users/ann/Library/Caches"),
            Some(GroupKind::Caches)
        );
    }
}
