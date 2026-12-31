//! What `sysinfo` tells on macOS and Windows. On Linux only the tests run it.
#![cfg(any(not(target_os = "linux"), test))]
#![cfg_attr(target_os = "linux", allow(dead_code))]

use murmur_proto::{Disk, DiskKind, Heat, Known, Missing};
use sysinfo::{Components, Disks};

use crate::{degrees, disks::once};

/// They can take for ever to answer, and are no part of this machine.
const NETWORK: [&str; 6] = ["smbfs", "nfs", "afpfs", "webdav", "autofs", "cifs"];

pub(crate) fn disks() -> Vec<Disk> {
    let Ok(all) = Disks::new_with_refreshed_list() else {
        return Vec::new();
    };
    let one = |disk: &sysinfo::Disk| {
        let file_system = disk.file_system().to_string_lossy().into_owned();
        let total = disk.total_space();
        if total == 0 || NETWORK.contains(&file_system.as_str()) {
            return None;
        }
        let place = disk.mount_point();
        let available = disk.available_space().min(total);
        // On macOS that is with what the system can free. This is without.
        let free = free(place).filter(|_| cfg!(target_os = "macos"));
        let device = disk.name().to_string_lossy().into_owned();
        let place = place.to_string_lossy().into_owned();
        let id = shared(&place, total, &file_system);
        let disk = Disk {
            place,
            device,
            file_system,
            kind: match disk.kind() {
                sysinfo::DiskKind::SSD => DiskKind::Ssd,
                sysinfo::DiskKind::HDD => DiskKind::Hdd,
                sysinfo::DiskKind::Unknown(_) => DiskKind::Unknown,
            },
            removable: disk.is_removable(),
            total,
            used: total - free.unwrap_or(available).min(total),
            available,
            purgeable: match free {
                Some(free) => Known::Is(available.saturating_sub(free)),
                None => Known::Missing(Missing::NotOnThisSystem),
            },
        };
        Some((id, disk))
    };
    once(all.iter().filter_map(one).collect())
}

/// The volumes of a Mac share one disk: "/" and "/System/Volumes/Data" have the same
/// size and the same free space.
fn shared(place: &str, total: u64, file_system: &str) -> String {
    let is_inner = place == "/" || place.starts_with("/System/Volumes/");
    match file_system == "apfs" && is_inner {
        true => format!("apfs {total}"),
        false => place.to_owned(),
    }
}

#[cfg(unix)]
fn free(place: &std::path::Path) -> Option<u64> {
    let stat = rustix::fs::statvfs(place).ok()?;
    Some(stat.f_bavail.saturating_mul(stat.f_frsize))
}

#[cfg(not(unix))]
fn free(_: &std::path::Path) -> Option<u64> {
    None
}

pub(crate) fn heat() -> Vec<Heat> {
    let Ok(all) = Components::new_with_refreshed_list() else {
        return Vec::new();
    };
    let one = |sensor: &sysinfo::Component| {
        Some(Heat {
            name: sensor.label().to_owned(),
            now: degrees(sensor.temperature()?)?,
            high: None,
            critical: sensor.critical().and_then(degrees),
        })
    };
    all.iter().filter_map(one).collect()
}

/// Bytes read and written since the last look, by all disks.
pub(crate) struct Traffic(Option<Disks>);

impl Traffic {
    pub(crate) fn new() -> Self {
        Self(Disks::new_with_refreshed_list().ok())
    }

    pub(crate) fn since(&mut self) -> Option<(u64, u64)> {
        let disks = self.0.as_mut()?;
        disks.refresh_specifics(true, sysinfo::DiskRefreshKind::nothing().with_io_usage());
        let mut seen = std::collections::HashSet::new();
        let mut sum = (0, 0);
        for disk in disks.iter() {
            let place = disk.mount_point().to_string_lossy();
            let file_system = disk.file_system().to_string_lossy();
            if seen.insert(shared(&place, disk.total_space(), &file_system)) {
                let usage = disk.usage();
                sum.0 += usage.read_bytes;
                sum.1 += usage.written_bytes;
            }
        }
        (!seen.is_empty()).then_some(sum)
    }
}
