//! What `Meter` asks on macOS and Windows.

use murmur_proto::{Gpu, Heat, Known, Missing, Pressure, Speed};

use crate::tenths;

/// Most PCs show their sensors only to an administrator.
pub(crate) const NO_HEAT: Missing = match cfg!(windows) {
    true => Missing::NeedsRights,
    false => Missing::NotTold,
};

pub(crate) fn gpus() -> Vec<Gpu> {
    let Ok(all) = sysinfo::Gpus::new_with_refreshed_list() else {
        return Vec::new();
    };
    let one = |gpu: &sysinfo::Gpu| {
        let name = gpu.model().or(gpu.vendor())?.to_owned();
        Some(Gpu {
            name,
            busy: Known::or(gpu.usage().map(tenths), Missing::NotTold),
            memory: Known::or(gpu.total_memory(), Missing::NotTold),
            memory_used: Known::or(gpu.used_memory(), Missing::NotTold),
        })
    };
    all.iter().filter_map(one).collect()
}

pub(crate) fn heat() -> Vec<Heat> {
    crate::other::heat()
}

pub(crate) fn cached() -> Known<u64> {
    if cfg!(windows) {
        return Known::Missing(Missing::NotTold);
    }
    let said = crate::say("/usr/bin/vm_stat", &[]);
    let cached = said.and_then(|said| crate::macos::cached(&said));
    Known::or(cached, Missing::Failed)
}

pub(crate) fn pressure() -> Known<Pressure> {
    if cfg!(windows) {
        return Known::Missing(Missing::NotOnThisSystem);
    }
    let asked = ["-n", "kern.memorystatus_vm_pressure_level"];
    let said = crate::say("/usr/sbin/sysctl", &asked);
    let pressure = said.and_then(|said| crate::macos::pressure(&said));
    Known::or(pressure, Missing::Failed)
}

pub(crate) const fn stalled() -> Known<u16> {
    Known::Missing(Missing::NotOnThisSystem)
}

pub(crate) const fn megahertz() -> Known<u32> {
    Known::Missing(Missing::NotTold)
}

/// Bytes that the disks moved.
pub(crate) struct Traffic(crate::other::Traffic);

impl Traffic {
    pub(crate) fn new() -> Self {
        Self(crate::other::Traffic::new())
    }

    pub(crate) fn since(&mut self) -> Option<Speed> {
        let (read, written) = self.0.since()?;
        Some(Speed { read, written })
    }
}
