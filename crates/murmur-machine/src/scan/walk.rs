//! Goes through all folders below a place.

use std::{
    collections::{BTreeMap, HashSet},
    ffi::OsString,
    fs::{self, Metadata},
    io::ErrorKind,
    path::{Path, PathBuf},
    sync::atomic::Ordering,
    time::{Duration, Instant},
};

use murmur_proto::{Group, GroupKind, Part};

use super::{Counters, kinds::Kinds, place::Place, tree};

/// Parts in memory, about 100 bytes each. With more, the smallest go.
const MOST_PARTS: usize = 100_000;
/// Unreadable folders and groups that are named.
const NAMED: usize = 20;
const LARGEST: usize = 5;
/// Works this long between two pauses, on systems where a thread cannot step back.
const WORK: Duration = Duration::from_millis(20);
const LOOKS: u32 = 256;

pub(super) struct Outcome {
    pub(super) root: Part,
    pub(super) unreadable: u64,
    pub(super) unreadable_places: Vec<String>,
    pub(super) groups: Vec<Group>,
}

/// One folder on the way down.
struct Level {
    part: Part,
    path: PathBuf,
    device: u64,
    /// Folders in it that are still to do.
    left: Vec<(OsString, Metadata)>,
    /// It, or a folder above it, belongs to a group.
    is_grouped: bool,
}

struct Walk<'a> {
    place: &'a Place,
    kinds: Kinds,
    counters: &'a Counters,
    /// Files with several names, and trees of Btrfs, that were counted.
    seen: HashSet<(u64, u64)>,
    trees: HashSet<u64>,
    parts: usize,
    least: u64,
    unreadable: u64,
    unreadable_places: Vec<String>,
    groups: BTreeMap<GroupKind, Group>,
    looks: u32,
    since: Instant,
}

/// Lets everything else on the machine go first. On Linux this also counts for the
/// disk, if its scheduler has priorities.
pub(super) fn step_back() {
    // On other systems it would slow down all of murmur.
    #[cfg(target_os = "linux")]
    let _ = rustix::process::setpriority_process(None, 19);
}

/// `None` if it was stopped.
pub(super) fn walk(place: &Place, own: &[PathBuf], counters: &Counters) -> Option<Outcome> {
    let mut walk = Walk {
        place,
        kinds: Kinds::new(own.to_vec()),
        counters,
        seen: HashSet::new(),
        trees: HashSet::new(),
        parts: 0,
        least: 1,
        unreadable: 0,
        unreadable_places: Vec::new(),
        groups: BTreeMap::new(),
        looks: 0,
        since: Instant::now(),
    };
    let found = fs::metadata(&place.root).ok()?;
    walk.trees.insert(device(&found));
    let first = walk.enter(place.root.clone(), String::new(), &found, false)?;
    let mut levels = vec![first];
    loop {
        let level = levels.last_mut()?;
        if let Some((name, found)) = level.left.pop() {
            let path = level.path.join(&name);
            if !walk.is_same_disk(&path, device(&found), level.device) {
                continue;
            }
            let is_grouped = level.is_grouped;
            let name = name.to_string_lossy().into_owned();
            let level = walk.enter(path, name, &found, is_grouped)?;
            levels.push(level);
            continue;
        }
        let done = levels.pop()?;
        let part = walk.leave(done);
        let Some(above) = levels.last_mut() else {
            return Some(walk.finish(part));
        };
        above.part.size += part.size;
        above.part.files += part.files;
        above.part.parts.push(part);
        if walk.parts > MOST_PARTS {
            walk.shrink(&mut levels);
        }
    }
}

impl Walk<'_> {
    /// Counts the files in a folder and notes its folders. `None` if somebody
    /// stopped the scan.
    fn enter(
        &mut self,
        path: PathBuf,
        name: String,
        found: &Metadata,
        is_grouped: bool,
    ) -> Option<Level> {
        let mut part = Part {
            name,
            size: size(found),
            ..Part::default()
        };
        self.parts += 1;
        self.count(part.size, 0);
        let mut left = Vec::new();
        let mut names = HashSet::new();
        let entries = match fs::read_dir(&path) {
            Ok(entries) => Some(entries),
            // Gone since its parent was read.
            Err(error) if error.kind() == ErrorKind::NotFound => None,
            Err(_) => {
                part.unreadable = true;
                self.unreadable += 1;
                if self.unreadable_places.len() < NAMED {
                    self.unreadable_places.push(self.below(&path));
                }
                None
            }
        };
        for entry in entries.into_iter().flatten().flatten() {
            self.pause()?;
            // Of a link itself, not of what it leads to.
            let Ok(found) = entry.metadata() else {
                continue;
            };
            let name = entry.file_name();
            if is_mark(&name) {
                names.insert(name.clone());
            }
            if found.is_dir() {
                left.push((name, found));
                continue;
            }
            if let Some(id) = shared(&found)
                && !self.seen.insert(id)
            {
                continue;
            }
            let size = size(&found);
            part.size += size;
            part.files += 1;
            self.count(size, 1);
            if size >= self.least {
                self.parts += 1;
                part.parts.push(Part {
                    name: name.to_string_lossy().into_owned(),
                    size,
                    files: 1,
                    is_file: true,
                    ..Part::default()
                });
                if part.parts.len() > tree::WIDEST * 4 {
                    self.parts -= tree::narrow(&mut part.parts, tree::WIDEST);
                }
            }
        }
        if !is_grouped {
            part.kind = self.kinds.of(&path, |name| {
                names.contains(OsString::from(name).as_os_str())
            });
        }
        Some(Level {
            is_grouped: is_grouped || part.kind.is_some(),
            part,
            device: device(found),
            path,
            left,
        })
    }

    fn leave(&mut self, level: Level) -> Part {
        let mut part = level.part;
        self.parts = self
            .parts
            .saturating_sub(tree::narrow(&mut part.parts, tree::WIDEST));
        if let Some(kind) = part.kind {
            let name = self.below(&level.path);
            let group = self.groups.entry(kind).or_insert_with(|| Group {
                kind,
                size: 0,
                count: 0,
                largest: Vec::new(),
            });
            group.size += part.size;
            group.count += 1;
            group.largest.push((name, part.size));
            group
                .largest
                .sort_by_key(|(_, size)| std::cmp::Reverse(*size));
            group.largest.truncate(LARGEST);
        }
        part
    }

    /// Makes the least size larger until there is room again.
    fn shrink(&mut self, levels: &mut [Level]) {
        while self.parts > MOST_PARTS / 2 {
            self.least = self.least.max(1024) * 4;
            let left = levels
                .iter_mut()
                .map(|level| tree::prune(&mut level.part, self.least));
            self.parts = left.sum();
        }
    }

    fn finish(self, root: Part) -> Outcome {
        let mut groups: Vec<_> = self.groups.into_values().collect();
        groups.sort_by_key(|group| std::cmp::Reverse(group.size));
        Outcome {
            root,
            unreadable: self.unreadable,
            unreadable_places: self.unreadable_places,
            groups,
        }
    }

    fn is_same_disk(&mut self, path: &Path, device: u64, above: u64) -> bool {
        let is_mount = self.place.mounted(path).is_some();
        if device == above && !is_mount {
            return true;
        }
        // A tree of Btrfs can be mounted in several places.
        self.place.goes_on(path) && self.trees.insert(device)
    }

    fn below(&self, path: &Path) -> String {
        let below = path.strip_prefix(&self.place.root).unwrap_or(path);
        below.to_string_lossy().into_owned()
    }

    fn count(&self, size: u64, files: u64) {
        self.counters.size.fetch_add(size, Ordering::Relaxed);
        self.counters.files.fetch_add(files, Ordering::Relaxed);
    }

    /// `None` if somebody stopped the scan.
    fn pause(&mut self) -> Option<()> {
        self.looks += 1;
        if self.looks < LOOKS {
            return Some(());
        }
        self.looks = 0;
        if self.counters.stop.load(Ordering::Relaxed) {
            return None;
        }
        let worked = self.since.elapsed();
        if !cfg!(target_os = "linux") && worked > WORK {
            std::thread::sleep(worked / 2);
            self.since = Instant::now();
        }
        Some(())
    }
}

/// Files that say what a folder is. Only these names are remembered.
fn is_mark(name: &OsString) -> bool {
    let marks = [
        "CACHEDIR.TAG",
        ".rustc_info.json",
        "pyvenv.cfg",
        "CMakeCache.txt",
    ];
    marks.iter().any(|mark| name == mark)
}

#[cfg(unix)]
fn size(found: &Metadata) -> u64 {
    use std::os::unix::fs::MetadataExt;
    found.blocks() * 512
}

/// A file that is only in the cloud takes no space here.
#[cfg(windows)]
fn size(found: &Metadata) -> u64 {
    use std::os::windows::fs::MetadataExt;
    const OFFLINE: u32 = 0x1000;
    const RECALL: u32 = 0x40_0000;
    match found.is_dir() || found.file_attributes() & (OFFLINE | RECALL) != 0 {
        true => 0,
        false => found.file_size(),
    }
}

#[cfg(unix)]
fn device(found: &Metadata) -> u64 {
    std::os::unix::fs::MetadataExt::dev(found)
}

/// Another disk in a folder is a kind of link there, and links are not followed.
#[cfg(not(unix))]
fn device(_: &Metadata) -> u64 {
    0
}

/// What is the same for all names of a file that has several.
#[cfg(unix)]
fn shared(found: &Metadata) -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    (found.nlink() > 1).then(|| (found.dev(), found.ino()))
}

#[cfg(not(unix))]
fn shared(_: &Metadata) -> Option<(u64, u64)> {
    None
}
