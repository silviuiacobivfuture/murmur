//! The disks of this machine. Several places on one disk count once, and network
//! drives, memory and pictures of disks are left out.

use murmur_proto::Disk;

#[cfg(target_os = "linux")]
pub(crate) use self::linux::disks;
#[cfg(not(target_os = "linux"))]
pub(crate) use crate::other::disks;

/// One entry of the list of mounts on Linux.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) struct Mount {
    /// Its numbers, such as "259:2".
    pub device: String,
    pub place: String,
    pub file_system: String,
    pub source: String,
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
impl Mount {
    /// Reads `/proc/self/mountinfo`.
    pub(crate) fn all(text: &str) -> Vec<Self> {
        let one = |line: &str| {
            let (left, right) = line.split_once(" - ")?;
            let mut left = left.split(' ').skip(2);
            let device = left.next()?.to_owned();
            let place = plain(left.nth(1)?);
            let mut right = right.split(' ');
            Some(Self {
                device,
                place,
                file_system: right.next()?.to_owned(),
                source: plain(right.next()?),
            })
        };
        text.lines().filter_map(one).collect()
    }

    /// Asking a network drive how full it is can take for ever.
    pub(crate) fn is_disk(&self) -> bool {
        const PICTURES: [&str; 3] = ["squashfs", "iso9660", "erofs"];
        let has_device = self.source.starts_with("/dev/")
            && !self.source.starts_with("/dev/loop")
            && !PICTURES.contains(&self.file_system.as_str());
        // In a container, `/` has no device that can be seen.
        let is_root = self.place == "/" && self.file_system == "overlay";
        has_device || is_root || self.file_system == "zfs"
    }

    /// What several places can share.
    pub(crate) fn disk(&self) -> &str {
        match self.file_system.as_str() {
            "zfs" => self.source.split('/').next().unwrap_or(&self.source),
            _ => &self.source,
        }
    }
}

/// Spaces and the like are written as `\040`.
fn plain(text: &str) -> String {
    let codes = [("\\040", " "), ("\\011", "\t"), ("\\012", "\n")];
    let text = codes.iter().fold(text.to_owned(), |text, (code, sign)| {
        text.replace(code, sign)
    });
    text.replace("\\134", "\\")
}

/// Keeps the shortest place of each disk, `/` first.
pub(crate) fn once(mut disks: Vec<(String, Disk)>) -> Vec<Disk> {
    disks.sort_by(|(_, one), (_, other)| {
        (one.place.len(), &one.place).cmp(&(other.place.len(), &other.place))
    });
    let mut seen = std::collections::HashSet::new();
    disks.retain(|(id, _)| seen.insert(id.clone()));
    disks.into_iter().map(|(_, disk)| disk).collect()
}

#[cfg(target_os = "linux")]
pub(crate) mod linux {
    use std::path::{Path, PathBuf};

    use murmur_proto::{Disk, DiskKind, Known, Missing};

    use super::{Mount, once};
    use crate::linux::{number, text};

    pub(crate) fn mounts() -> Vec<Mount> {
        Mount::all(&text("/proc/self/mountinfo").unwrap_or_default())
    }

    /// Total, used and available bytes.
    pub(crate) fn space(place: &Path) -> Option<(u64, u64, u64)> {
        let stat = rustix::fs::statvfs(place).ok()?;
        let bytes = |blocks: u64| blocks.saturating_mul(stat.f_frsize);
        let used = stat.f_blocks.saturating_sub(stat.f_bfree);
        (stat.f_blocks > 0).then(|| (bytes(stat.f_blocks), bytes(used), bytes(stat.f_bavail)))
    }

    pub(crate) fn disks() -> Vec<Disk> {
        let one = |mount: Mount| {
            let (total, used, available) = space(Path::new(&mount.place))?;
            let block = block(&mount);
            let disk = Disk {
                kind: kind(block.as_deref()),
                removable: block
                    .and_then(|block| number(block.join("removable")))
                    .is_some_and(|removable| removable == 1),
                place: mount.place.clone(),
                device: mount.source.clone(),
                file_system: mount.file_system.clone(),
                total,
                used,
                available,
                purgeable: Known::Missing(Missing::NotOnThisSystem),
            };
            Some((mount.disk().to_owned(), disk))
        };
        let mounts = mounts().into_iter().filter(Mount::is_disk);
        once(mounts.filter_map(one).collect())
    }

    /// Where the system describes the whole disk that this is a part of.
    fn block(mount: &Mount) -> Option<PathBuf> {
        let by_number = Path::new("/sys/dev/block").join(&mount.device);
        let path = by_number.canonicalize().ok().or_else(|| {
            // Btrfs has numbers of its own.
            let device = Path::new(&mount.source).canonicalize().ok()?;
            let by_name = Path::new("/sys/class/block").join(device.file_name()?);
            by_name.canonicalize().ok()
        })?;
        match path.join("partition").exists() {
            true => path.parent().map(Path::to_owned),
            false => Some(path),
        }
    }

    fn kind(block: Option<&Path>) -> DiskKind {
        match block.and_then(|block| number(block.join("queue/rotational"))) {
            Some(0) => DiskKind::Ssd,
            Some(_) => DiskKind::Hdd,
            None => DiskKind::Unknown,
        }
    }
}
