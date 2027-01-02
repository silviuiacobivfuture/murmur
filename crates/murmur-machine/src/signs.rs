//! The few numbers that help to find out later why a machine is gone.

use std::{path::Path, time::Duration};

use murmur_proto::{Charging, Known, Signs};
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, get_current_pid};

use crate::Meter;

/// Other systems than Linux start a program for it, which costs more than all else here.
const BATTERY: Duration = match cfg!(target_os = "linux") {
    true => Duration::from_secs(25),
    false => Duration::from_secs(600),
};

impl Meter {
    /// Shares are about the time since the last look.
    pub fn signs(&mut self, at: u64) -> Signs {
        let (point, reading) = self.point(at);
        let is_hot = |heat: &murmur_proto::Heat| {
            let limit = heat.critical.or(heat.high);
            limit.is_some_and(|limit| heat.now >= limit)
        };
        let battery = self.battery(BATTERY);
        let used = battery
            .value()
            .filter(|battery| battery.state == Charging::Discharging);
        Signs {
            at,
            cpu: point.cpu,
            memory: point.memory,
            swap: point.swap,
            disk: point.disk_full,
            heat: point.heat,
            too_hot: reading.heat.iter().any(is_hot),
            battery: used.map(|battery| u8::try_from(battery.charge / 10).unwrap_or(100).min(100)),
            uptime: booted().map_or(0, |began| at.saturating_sub(began) / 1000),
            own_memory: own_memory(),
        }
    }
}

/// When this computer started, in Unix milliseconds.
pub fn booted() -> Option<u64> {
    System::boot_time().ok().map(|seconds| seconds * 1000)
}

/// Bytes that this process uses.
fn own_memory() -> u64 {
    let (Ok(own), Ok(mut system)) = (get_current_pid(), System::new()) else {
        return 0;
    };
    let parts = ProcessRefreshKind::nothing().with_memory().without_tasks();
    system.refresh_processes_specifics(ProcessesToUpdate::Some(&[own]), true, parts);
    system.process(own).map_or(0, sysinfo::Process::memory)
}

impl Meter {
    fn battery(&mut self, every: Duration) -> Known<murmur_proto::Battery> {
        self.battery
            .get(every, || crate::specs::battery(Path::new("/")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_look_has_believable_numbers() {
        let mut meter = Meter::default();
        let signs = meter.signs(murmur_now());
        assert!(signs.memory > 0 && signs.memory <= 1000, "{signs:?}");
        assert!(signs.cpu <= 1000 && signs.disk <= 1000, "{signs:?}");
        assert!(signs.uptime > 0 && signs.own_memory > 0, "{signs:?}");
    }

    fn murmur_now() -> u64 {
        let now = std::time::SystemTime::now();
        let since = now.duration_since(std::time::UNIX_EPOCH).unwrap();
        u64::try_from(since.as_millis()).unwrap()
    }
}
