//! Measures how busy the machine is. Shares and speeds are about the time since the
//! last look, so one `Meter` serves the history and those who watch.

use std::{
    path::Path,
    time::{Duration, Instant},
};

use murmur_core::Label;
use murmur_proto::{
    Battery, Cpu, Disk, Gpu, Heat, Known, Live, Memory, Missing, NetLoad, Point, Speed, Swap,
};
use sysinfo::{
    CpuRefreshKind, MemoryRefreshKind, Networks, ProcessRefreshKind, ProcessesToUpdate,
    RefreshKind, System,
};

use crate::{
    disks::disks,
    here::{NO_HEAT, Traffic, cached, gpus, heat, megahertz, pressure, stalled},
    load::{self, Raw},
    share, tenths,
};

/// Some sensors take the processor a hundred times longer than all else, and do not
/// change quickly.
const SENSORS: Duration = Duration::from_secs(10);
/// On other systems than Linux it takes a program to ask the battery.
const BATTERY: Duration = match cfg!(target_os = "linux") {
    true => SENSORS,
    false => Duration::from_secs(60),
};

/// What every look measures.
pub struct Reading {
    pub disks: Vec<Disk>,
    pub heat: Vec<Heat>,
    pub memory: Memory,
    swap: Swap,
    cpu: Cpu,
    nets: Vec<NetLoad>,
    disk_speed: Option<Speed>,
    over_ms: u64,
}

pub struct Meter {
    system: Option<System>,
    nets: Option<Networks>,
    /// Only while somebody watches: a list of all processes takes memory.
    processes: Option<System>,
    traffic: Traffic,
    pub(crate) battery: Kept<Known<Battery>>,
    heat: Kept<Vec<Heat>>,
    gpus: Kept<Vec<Gpu>>,
    last: Instant,
    /// CPU, network and disks since the last point of the history.
    sum: Sum,
}

/// What was measured, and when.
pub(crate) struct Kept<T>(Option<(Instant, T)>);

impl<T: Clone> Kept<T> {
    pub(crate) fn get(&mut self, every: Duration, measure: impl FnOnce() -> T) -> T {
        if let Some((at, value)) = &self.0
            && at.elapsed() < every
        {
            return value.clone();
        }
        let value = measure();
        self.0 = Some((Instant::now(), value.clone()));
        value
    }
}

#[derive(Default)]
struct Sum {
    millis: u64,
    cpu: u64,
    net: Speed,
    disk: Speed,
}

impl Default for Meter {
    fn default() -> Self {
        let parts = RefreshKind::nothing()
            .with_cpu(CpuRefreshKind::nothing().with_usage())
            .with_memory(MemoryRefreshKind::everything());
        Self {
            system: System::new_with_specifics(parts).ok(),
            nets: Networks::new_with_refreshed_list().ok(),
            processes: None,
            traffic: Traffic::new(),
            battery: Kept(None),
            heat: Kept(None),
            gpus: Kept(None),
            last: Instant::now(),
            sum: Sum::default(),
        }
    }
}

impl Meter {
    /// Begins to look at processes. Their first shares come with the next look, which
    /// should be a moment later.
    pub fn watch(&mut self) {
        if self.processes.is_none() {
            self.processes = System::new().ok();
            self.refresh_processes();
        }
        self.look();
    }

    pub fn rest(&mut self) {
        self.processes = None;
        self.battery = Kept(None);
        self.gpus = Kept(None);
    }

    fn refresh_processes(&mut self) {
        if let Some(system) = &mut self.processes {
            let parts = ProcessRefreshKind::nothing()
                .with_cpu()
                .with_memory()
                .without_tasks();
            system.refresh_processes_specifics(ProcessesToUpdate::All, true, parts);
        }
    }

    /// A point of the history, about the time since the last one.
    pub fn point(&mut self, at: u64) -> (Point, Reading) {
        let reading = self.look();
        let sum = std::mem::take(&mut self.sum);
        let millis = sum.millis.max(1);
        let each_second = |speed: Speed| Speed {
            read: speed.read.saturating_mul(1000) / millis,
            written: speed.written.saturating_mul(1000) / millis,
        };
        let fullest = reading.disks.iter().map(|disk| {
            // As `df` does: without what the system keeps for itself.
            share(disk.used, disk.used + disk.available)
        });
        let places = reading.swap.places.iter();
        let (used, total) = places.fold((0, 0), |(used, total), place| {
            (used + place.used, total + place.total)
        });
        let point = Point {
            at,
            cpu: u16::try_from(sum.cpu / millis).unwrap_or(1000).min(1000),
            memory: share(reading.memory.used, reading.memory.total),
            swap: share(used, total),
            heat: reading.heat.iter().map(|heat| heat.now).max(),
            net: each_second(sum.net),
            disk: reading.disk_speed.map(|_| each_second(sum.disk)),
            disk_full: fullest.max().unwrap_or(0),
        };
        (point, reading)
    }

    /// `claudes` are the processes of the agents here.
    pub fn live(&mut self, number: u64, at: u64, claudes: &[(u32, Label)]) -> Live {
        self.refresh_processes();
        let reading = self.look();
        let (processes, agents) = match &self.processes {
            Some(system) => {
                let threads = u16::try_from(reading.cpu.cores.len().max(1)).unwrap_or(u16::MAX);
                let raw = system.processes().values().map(|process| Raw {
                    id: process.pid().as_u32(),
                    parent: process.parent().map(sysinfo::Pid::as_u32),
                    name: process.name().to_string_lossy().into_owned(),
                    cpu: process.cpu_usage() / f32::from(threads),
                    memory: process.memory(),
                });
                let (processes, agents) = load::sort(&raw.collect::<Vec<_>>(), claudes);
                (Known::Is(processes), Known::Is(agents))
            }
            None => (
                Known::Missing(Missing::Failed),
                Known::Missing(Missing::Failed),
            ),
        };
        let gpus = Some(self.gpus.get(SENSORS, gpus)).filter(|gpus| !gpus.is_empty());
        Live {
            number,
            at,
            over_ms: reading.over_ms,
            cpu: reading.cpu,
            memory: Memory {
                pressure: pressure(),
                cached: cached(),
                ..reading.memory
            },
            swap: reading.swap,
            disks: reading.disks,
            disk_speed: Known::or(reading.disk_speed, Missing::NotTold),
            nets: reading.nets,
            heat: match reading.heat.is_empty() {
                true => Known::Missing(NO_HEAT),
                false => Known::Is(reading.heat),
            },
            battery: self
                .battery
                .get(BATTERY, || crate::specs::battery(Path::new("/"))),
            gpus: Known::or(gpus, Missing::NotTold),
            processes,
            agents,
        }
    }

    fn look(&mut self) -> Reading {
        let over = self.last.elapsed();
        self.last = Instant::now();
        let over_ms = u64::try_from(over.as_millis()).unwrap_or(u64::MAX).max(1);
        if let Some(system) = &mut self.system {
            system.refresh_cpu_usage();
            system.refresh_memory();
        }
        let (all, cores, total, available) = match &self.system {
            Some(system) => (
                tenths(system.global_cpu_usage()),
                system
                    .cpus()
                    .iter()
                    .map(|cpu| tenths(cpu.usage()))
                    .collect(),
                system.total_memory(),
                system.available_memory(),
            ),
            None => (0, Vec::new(), 0, 0),
        };
        let mut nets = Vec::new();
        if let Some(all) = &mut self.nets {
            all.refresh(true);
            for (name, net) in all.iter() {
                let name = name.to_string_lossy();
                if is_loopback(&name) {
                    continue;
                }
                let bytes = Speed {
                    read: net.received(),
                    written: net.transmitted(),
                };
                let is_real = is_real(&name);
                if is_real {
                    self.sum.net.read += bytes.read;
                    self.sum.net.written += bytes.written;
                }
                nets.push(NetLoad {
                    name: name.into_owned(),
                    is_real,
                    speed: per_second(bytes, over_ms),
                });
            }
            nets.sort_by(|one, other| {
                (!one.is_real, &one.name).cmp(&(!other.is_real, &other.name))
            });
        }
        let moved = self.traffic.since();
        if let Some(moved) = moved {
            self.sum.disk.read += moved.read;
            self.sum.disk.written += moved.written;
        }
        self.sum.cpu += u64::from(all) * over_ms;
        self.sum.millis += over_ms;
        Reading {
            disks: disks(),
            heat: self.heat.get(SENSORS, heat),
            memory: Memory {
                total,
                used: total.saturating_sub(available),
                available,
                cached: Known::Missing(Missing::Failed),
                pressure: Known::Missing(Missing::NotOnThisSystem),
                stalled: stalled(),
            },
            swap: self.swap(),
            cpu: Cpu {
                all,
                cores,
                load: load(),
                megahertz: megahertz(),
            },
            nets,
            disk_speed: moved.map(|moved| per_second(moved, over_ms)),
            over_ms,
        }
    }

    #[cfg(target_os = "linux")]
    #[expect(clippy::unused_self, reason = "other systems need it")]
    fn swap(&self) -> Swap {
        crate::linux::swap(Path::new("/"))
    }

    #[cfg(not(target_os = "linux"))]
    fn swap(&self) -> Swap {
        use murmur_proto::{SwapKind, SwapPlace};
        let kind = match cfg!(windows) {
            true => SwapKind::PageFile,
            false => SwapKind::Swap,
        };
        let system = self.system.as_ref();
        let place = system.map(|system| SwapPlace {
            kind,
            total: system.total_swap(),
            used: system.used_swap(),
        });
        let places = place.filter(|place| place.total > 0).into_iter().collect();
        Swap { kind, places }
    }
}

fn per_second(bytes: Speed, over_ms: u64) -> Speed {
    let each = |bytes: u64| bytes.saturating_mul(1000) / over_ms;
    Speed {
        read: each(bytes.read),
        written: each(bytes.written),
    }
}

fn is_loopback(name: &str) -> bool {
    name == "lo" || name == "lo0" || name.starts_with("Loopback")
}

fn is_real(name: &str) -> bool {
    if cfg!(target_os = "linux") {
        let folder = Path::new("/sys/class/net").join(name);
        return folder.join("device").exists();
    }
    match cfg!(target_os = "macos") {
        true => name.starts_with("en"),
        false => !["vEthernet", "Virtual", "VPN", "Tailscale"]
            .iter()
            .any(|word| name.contains(word)),
    }
}

/// In hundredths. Windows counts nothing like it.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "it is a small number"
)]
fn load() -> Known<[u32; 3]> {
    if cfg!(windows) {
        return Known::Missing(Missing::NotOnThisSystem);
    }
    let hundredths = |load: f64| (load * 100.0).round().clamp(0.0, 1e9) as u32;
    let load = System::load_average().ok();
    let load = load.map(|load| [load.one, load.five, load.fifteen].map(hundredths));
    Known::or(load, Missing::Failed)
}
