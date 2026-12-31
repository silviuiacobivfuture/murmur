//! What `Meter` asks on Linux.

use std::path::Path;

use murmur_proto::{Gpu, Heat, Known, Missing, Pressure, Speed};

use crate::linux;

pub(crate) const NO_HEAT: Missing = Missing::NotTold;

fn root() -> &'static Path {
    Path::new("/")
}

pub(crate) fn gpus() -> Vec<Gpu> {
    linux::gpus(root())
}

pub(crate) fn heat() -> Vec<Heat> {
    linux::heat(root())
}

pub(crate) fn cached() -> Known<u64> {
    Known::or(linux::cached(root()), Missing::Failed)
}

pub(crate) const fn pressure() -> Known<Pressure> {
    Known::Missing(Missing::NotOnThisSystem)
}

pub(crate) fn stalled() -> Known<u16> {
    // Some systems build Linux without it.
    Known::or(linux::stalled(root()), Missing::NotTold)
}

/// The fastest core now.
pub(crate) fn megahertz() -> Known<u32> {
    let cores = linux::entries(Path::new("/sys/devices/system/cpu/cpufreq"));
    let now = cores
        .iter()
        .filter_map(|core| linux::number(core.join("scaling_cur_freq")));
    let fastest = now.max().and_then(|khz| u32::try_from(khz / 1000).ok());
    Known::or(fastest, Missing::NotTold)
}

/// Bytes that the disks moved.
pub(crate) struct Traffic(Option<(u64, u64)>);

impl Traffic {
    pub(crate) fn new() -> Self {
        Self(linux::disk_bytes(root()))
    }

    pub(crate) fn since(&mut self) -> Option<Speed> {
        let before = std::mem::replace(&mut self.0, linux::disk_bytes(root()));
        let (now, before) = (self.0?, before?);
        Some(Speed {
            read: now.0.saturating_sub(before.0),
            written: now.1.saturating_sub(before.1),
        })
    }
}
