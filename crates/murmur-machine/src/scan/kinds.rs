//! Finds folders that people know by what they are for.

use std::{
    ffi::OsStr,
    path::{Path, PathBuf},
};

use murmur_proto::GroupKind;

pub(super) struct Kinds {
    own: Vec<PathBuf>,
}

/// Places that are the same on each machine of a system, without the disk.
const PLACES: [(&str, GroupKind); 25] = [
    ("/usr", GroupKind::System),
    ("/boot", GroupKind::System),
    ("/opt", GroupKind::System),
    ("/lib", GroupKind::System),
    ("/lib64", GroupKind::System),
    ("/nix/store", GroupKind::System),
    ("/snap", GroupKind::System),
    ("/System", GroupKind::System),
    ("/Applications", GroupKind::System),
    ("/Library", GroupKind::System),
    ("/Windows", GroupKind::System),
    ("/Program Files", GroupKind::System),
    ("/Program Files (x86)", GroupKind::System),
    ("/ProgramData", GroupKind::System),
    ("/$Recycle.Bin", GroupKind::Trash),
    ("/$RECYCLE.BIN", GroupKind::Trash),
    ("/var/log", GroupKind::Logs),
    ("/private/var/log", GroupKind::Logs),
    ("/var/cache", GroupKind::Caches),
    ("/private/var/folders", GroupKind::Caches),
    ("/var/lib/docker", GroupKind::Containers),
    ("/var/lib/containerd", GroupKind::Containers),
    ("/var/lib/containers", GroupKind::Containers),
    ("/var/lib/flatpak", GroupKind::System),
    ("/var/lib/snapd", GroupKind::System),
];

/// Places in the home folder of anybody.
const AT_HOME: [(&str, GroupKind); 17] = [
    ("Downloads", GroupKind::Downloads),
    (".cache", GroupKind::Caches),
    ("Library/Caches", GroupKind::Caches),
    ("AppData/Local/Temp", GroupKind::Caches),
    (".npm", GroupKind::Caches),
    (".cargo/registry", GroupKind::Caches),
    (".cargo/git", GroupKind::Caches),
    (".gradle", GroupKind::Caches),
    (".local/share/pnpm/store", GroupKind::Caches),
    (".m2/repository", GroupKind::Libraries),
    ("go/pkg/mod", GroupKind::Libraries),
    (".local/share/Trash", GroupKind::Trash),
    (".Trash", GroupKind::Trash),
    (".local/share/containers", GroupKind::Containers),
    (
        "Library/Containers/com.docker.docker",
        GroupKind::Containers,
    ),
    (".docker", GroupKind::Containers),
    ("Library/Logs", GroupKind::Logs),
];

impl Kinds {
    pub(super) const fn new(own: Vec<PathBuf>) -> Self {
        Self { own }
    }

    /// `holds` says if a file or folder of this name is directly in it.
    pub(super) fn of(&self, folder: &Path, holds: impl Fn(&str) -> bool) -> Option<GroupKind> {
        if self.own.iter().any(|own| own == folder) {
            return Some(GroupKind::Murmur);
        }
        let place = without_disk(folder);
        let find = |all: &[(&str, GroupKind)], place: &str| {
            let found = all.iter().find(|(known, _)| *known == place);
            found.map(|(_, kind)| *kind)
        };
        if let Some(kind) = find(&PLACES, &place) {
            return Some(kind);
        }
        if let Some(kind) = at_home(&place).and_then(|place| find(&AT_HOME, place)) {
            return Some(kind);
        }
        let name = folder.file_name().and_then(OsStr::to_str)?;
        match name {
            "node_modules" => Some(GroupKind::Libraries),
            _ if holds("pyvenv.cfg") => Some(GroupKind::Libraries),
            "__pycache__" | "DerivedData" | ".next" => Some(GroupKind::Builds),
            "target" if holds("CACHEDIR.TAG") || holds(".rustc_info.json") => {
                Some(GroupKind::Builds)
            }
            _ if holds("CMakeCache.txt") => Some(GroupKind::Builds),
            // What many programs put there so that backups leave it out.
            _ if holds("CACHEDIR.TAG") => Some(GroupKind::Caches),
            _ => None,
        }
    }
}

/// `/Users/ann` for `C:\Users\ann`, and on a Mac without the volume of the data.
fn without_disk(folder: &Path) -> String {
    let text = folder.to_string_lossy();
    if cfg!(windows) {
        let text = text.replace('\\', "/");
        return text
            .split_once(':')
            .map_or(text.clone(), |(_, rest)| rest.to_owned());
    }
    let data = text.strip_prefix("/System/Volumes/Data");
    match data.filter(|rest| rest.starts_with('/')) {
        Some(rest) => rest.to_owned(),
        None => text.into_owned(),
    }
}

/// The rest of a path that is in somebody's home folder.
fn at_home(place: &str) -> Option<&str> {
    if let Some(rest) = place.strip_prefix("/root/") {
        return Some(rest);
    }
    let homes = ["/home/", "/Users/"];
    let inner = homes.iter().find_map(|homes| place.strip_prefix(homes))?;
    inner.split_once('/').map(|(_, rest)| rest)
}
