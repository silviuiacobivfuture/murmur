//! Where a scan begins, and what is still the same disk.

use std::path::{Path, PathBuf};

use super::Problem;
use crate::disks::{Mount, disks};

#[derive(Debug, Clone)]
pub(super) struct Place {
    /// As the Human knows it.
    pub(super) name: String,
    pub(super) root: PathBuf,
    /// What is used on the disk, if this is a whole one.
    pub(super) used: Option<u64>,
    /// All mounts, on Linux.
    pub(super) mounts: Vec<Mount>,
}

impl Place {
    pub(super) fn find(wanted: Option<&str>) -> Result<Self, Problem> {
        let disks = disks();
        let name = match wanted {
            Some(wanted) => wanted.to_owned(),
            None => {
                let home = std::env::home_dir().unwrap_or_else(|| PathBuf::from("/"));
                let holds = disks.iter().filter(|disk| home.starts_with(&disk.place));
                let nearest = holds.max_by_key(|disk| disk.place.len());
                nearest.ok_or(Problem::NoFolder)?.place.clone()
            }
        };
        let path = Path::new(&name);
        // A name such as \\server\share would ask another machine.
        if !path.is_absolute() || name.starts_with("\\\\") || name.starts_with("//") {
            return Err(Problem::NoFolder);
        }
        if let Some(disk) = disks.iter().find(|disk| disk.place == name) {
            return Ok(Self {
                root: root_of(path),
                used: Some(disk.used),
                mounts: mounts(),
                name,
            });
        }
        let mounts = mounts();
        // Before it is touched, since a dead network drive does not answer.
        if on(&mounts, path).is_some_and(|mount| !may_scan(mount)) {
            return Err(Problem::NotHere);
        }
        let root = path.canonicalize().map_err(|_| Problem::NoFolder)?;
        if on(&mounts, &root).is_some_and(|mount| !may_scan(mount)) {
            return Err(Problem::NotHere);
        }
        match root.is_dir() {
            true => Ok(Self {
                name,
                root,
                used: None,
                mounts,
            }),
            false => Err(Problem::NoFolder),
        }
    }

    /// With what is used now, since a scan can take minutes. Without the mounts.
    pub(super) fn again(self) -> Self {
        let disk = disks().into_iter().find(|disk| disk.place == self.name);
        Self {
            used: self.used.map(|used| disk.map_or(used, |disk| disk.used)),
            mounts: Vec::new(),
            ..self
        }
    }

    /// Whether to go into a folder that lies on another device than its parent, or
    /// where something is mounted.
    pub(super) fn goes_on(&self, folder: &Path) -> bool {
        let Some(here) = on(&self.mounts, &self.root) else {
            return false;
        };
        // Only this has several trees on one disk.
        if here.file_system != "btrfs" {
            return false;
        }
        match self.mounted(folder) {
            Some(mount) => mount.source == here.source,
            None => true,
        }
    }

    pub(super) fn mounted(&self, folder: &Path) -> Option<&Mount> {
        let at = |mount: &&Mount| Path::new(&mount.place) == folder;
        // The last one covers the others.
        self.mounts.iter().rev().find(at)
    }
}

/// The mount that a path is on.
fn on<'a>(mounts: &'a [Mount], path: &Path) -> Option<&'a Mount> {
    let holds = mounts
        .iter()
        .filter(|mount| path.starts_with(Path::new(&mount.place)));
    holds.max_by_key(|mount| Path::new(&mount.place).components().count())
}

fn may_scan(mount: &Mount) -> bool {
    mount.is_disk() || mount.file_system == "tmpfs"
}

/// On a Mac, "/" holds only the system, and shows the Human's files as links to
/// another volume of the same disk.
fn root_of(place: &Path) -> PathBuf {
    let data = Path::new("/System/Volumes/Data");
    match cfg!(target_os = "macos") && place == Path::new("/") && data.is_dir() {
        true => data.to_owned(),
        false => place.to_owned(),
    }
}

#[cfg(target_os = "linux")]
fn mounts() -> Vec<Mount> {
    crate::disks::linux::mounts()
}

#[cfg(not(target_os = "linux"))]
fn mounts() -> Vec<Mount> {
    Vec::new()
}
