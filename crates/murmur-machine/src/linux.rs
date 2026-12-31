//! What Linux tells in files. Each function gets the folder that stands for `/`, so
//! that samples of other machines can be read too.
#![cfg_attr(not(target_os = "linux"), allow(dead_code))]

use std::{
    fs,
    path::{Path, PathBuf},
};

use murmur_proto::{Battery, Charging, Gpu, Heat, Known, Missing, Swap, SwapKind, SwapPlace};

use crate::{degrees, share};

const SECTOR: u64 = 512;

pub(crate) fn text(path: impl AsRef<Path>) -> Option<String> {
    let text = fs::read_to_string(path).ok()?;
    Some(text.trim().to_owned()).filter(|text| !text.is_empty())
}

pub(crate) fn number(path: impl AsRef<Path>) -> Option<u64> {
    text(path)?.parse().ok()
}

/// What is in a folder, by name.
pub(crate) fn entries(folder: &Path) -> Vec<PathBuf> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    let mut paths: Vec<_> = entries.map(|entry| entry.path()).collect();
    paths.sort();
    paths
}

fn name(path: &Path) -> String {
    let name = path.file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

/// Files in memory that can go, as `free` counts them.
pub(crate) fn cached(root: &Path) -> Option<u64> {
    let text = text(root.join("proc/meminfo"))?;
    let field = |wanted: &str| {
        let line = text.lines().find_map(|line| line.strip_prefix(wanted))?;
        let number = line.trim_start_matches(':').split_whitespace().next()?;
        Some(number.parse::<u64>().ok()? * 1024)
    };
    let files = field("Cached")? + field("Buffers")? + field("SReclaimable").unwrap_or(0);
    // Shared memory is counted there too, and cannot go.
    Some(files.saturating_sub(field("Shmem").unwrap_or(0)))
}

/// The share of the last 10 seconds in which something waited for memory.
pub(crate) fn stalled(root: &Path) -> Option<u16> {
    let text = text(root.join("proc/pressure/memory"))?;
    let some = text.lines().find_map(|line| line.strip_prefix("some "))?;
    let share = some.split_whitespace().next()?.strip_prefix("avg10=")?;
    Some(crate::tenths(share.parse().ok()?))
}

pub(crate) fn swap(root: &Path) -> Swap {
    let text = text(root.join("proc/swaps")).unwrap_or_default();
    let places = text.lines().skip(1).filter_map(|line| {
        // A path has its spaces written as \040.
        let mut fields = line.split_whitespace();
        let path = fields.next()?;
        let mut sizes = fields.skip(1).map(|field| field.parse::<u64>().ok());
        Some(SwapPlace {
            kind: match path.contains("/zram") {
                true => SwapKind::Zram,
                false => SwapKind::Swap,
            },
            total: sizes.next()?? * 1024,
            used: sizes.next()?? * 1024,
        })
    });
    Swap {
        kind: SwapKind::Swap,
        places: places.collect(),
    }
}

/// Bytes read and written since the start, by all real disks.
pub(crate) fn disk_bytes(root: &Path) -> Option<(u64, u64)> {
    let mut found = None;
    for disk in entries(&root.join("sys/block")) {
        // Neither memory, nor files, nor what lies on another disk here.
        if !disk.join("device").exists() {
            continue;
        }
        let Some(stat) = text(disk.join("stat")) else {
            continue;
        };
        let fields: Vec<u64> = stat.split_whitespace().flat_map(str::parse).collect();
        if let (Some(read), Some(written)) = (fields.get(2), fields.get(6)) {
            let (reads, writes) = found.unwrap_or((0, 0));
            found = Some((reads + read * SECTOR, writes + written * SECTOR));
        }
    }
    found
}

#[expect(clippy::cast_precision_loss, reason = "far below what a float holds")]
fn millidegrees(path: PathBuf) -> Option<i32> {
    let value: i64 = text(path)?.parse().ok()?;
    degrees(value as f32 / 1000.0)
}

pub(crate) fn heat(root: &Path) -> Vec<Heat> {
    let mut found = Vec::new();
    for chip in entries(&root.join("sys/class/hwmon")) {
        let chip_name = text(chip.join("name")).unwrap_or_else(|| name(&chip));
        for input in entries(&chip) {
            let file = name(&input);
            let Some(sensor) = file.strip_suffix("_input") else {
                continue;
            };
            if !sensor.starts_with("temp") {
                continue;
            }
            let Some(now) = millidegrees(input) else {
                continue;
            };
            let limit = |kind: &str| millidegrees(chip.join(format!("{sensor}_{kind}")));
            let label = text(chip.join(format!("{sensor}_label")));
            found.push(Heat {
                name: match label {
                    Some(label) => format!("{chip_name} {label}"),
                    None => chip_name.clone(),
                },
                now,
                high: limit("max"),
                critical: limit("crit"),
            });
        }
    }
    if found.is_empty() {
        // Small boards often have only these.
        for zone in entries(&root.join("sys/class/thermal")) {
            let Some(now) = millidegrees(zone.join("temp")) else {
                continue;
            };
            found.push(Heat {
                name: text(zone.join("type")).unwrap_or_else(|| name(&zone)),
                now,
                high: None,
                critical: None,
            });
        }
    }
    found
}

/// All batteries of the machine as one. Those of a mouse or a phone do not count.
pub(crate) fn battery(root: &Path) -> Option<Battery> {
    let supplies = entries(&root.join("sys/class/power_supply"));
    let is_own = |path: &PathBuf| {
        text(path.join("type")).as_deref() == Some("Battery")
            && text(path.join("scope")).as_deref() != Some("Device")
            && text(path.join("present")).as_deref() != Some("0")
    };
    let own: Vec<_> = supplies.into_iter().filter(is_own).collect();
    let first = own.first()?;
    let sum = |what: &str| {
        let of = |path: &PathBuf| {
            let energy = number(path.join(format!("energy_{what}")));
            energy.or_else(|| number(path.join(format!("charge_{what}"))))
        };
        own.iter().map(of).sum::<Option<u64>>()
    };
    let full = sum("full");
    let charge = match (own.len(), number(first.join("capacity")), sum("now"), full) {
        (1, Some(percent), _, _) => share(percent, 100),
        (_, _, Some(now), Some(full)) => share(now, full),
        (_, percent, _, _) => share(percent?, 100),
    };
    let states: Vec<_> = own
        .iter()
        .filter_map(|path| text(path.join("status")))
        .collect();
    let any = |state: &str| states.iter().any(|one| one == state);
    Some(Battery {
        charge,
        state: match () {
            () if any("Charging") => Charging::Charging,
            () if any("Discharging") => Charging::Discharging,
            () if any("Full") => Charging::Full,
            () if any("Not charging") => Charging::Idle,
            () => Charging::Unknown,
        },
        health: match (full, sum("full_design")) {
            (Some(full), Some(design)) if design > 0 => Known::Is(share(full, design)),
            _ => Known::Missing(Missing::NotTold),
        },
    })
}

/// Only the driver for AMD tells how busy it is without a program of its maker.
pub(crate) fn gpus(root: &Path) -> Vec<Gpu> {
    let mut found = Vec::new();
    for card in entries(&root.join("sys/class/drm")) {
        // Not its outputs, such as card0-DP-1.
        let is_card = name(&card)
            .strip_prefix("card")
            .is_some_and(|number| number.bytes().all(|byte| byte.is_ascii_digit()));
        let device = card.join("device");
        let (true, Some(vendor)) = (is_card, text(device.join("vendor"))) else {
            continue;
        };
        let known = |file: &str| Known::or(number(device.join(file)), Missing::NotTold);
        let busy = number(device.join("gpu_busy_percent"));
        found.push(Gpu {
            name: gpu_name(
                root,
                &vendor,
                &text(device.join("device")).unwrap_or_default(),
            ),
            busy: Known::or(busy.map(|busy| share(busy, 100)), Missing::NotTold),
            memory: known("mem_info_vram_total"),
            memory_used: known("mem_info_vram_used"),
        });
    }
    found
}

/// From the list of devices that most systems have.
fn gpu_name(root: &Path, vendor: &str, device: &str) -> String {
    let short = |id: &str| id.trim_start_matches("0x").to_lowercase();
    let (vendor, device) = (short(vendor), short(device));
    let maker = match vendor.as_str() {
        "10de" => "NVIDIA",
        "1002" => "AMD",
        "8086" => "Intel",
        _ => "Graphics",
    };
    let lists = ["usr/share/hwdata/pci.ids", "usr/share/misc/pci.ids"];
    let list = lists.iter().find_map(|path| fs::read(root.join(path)).ok());
    let list = list.map(|bytes| String::from_utf8_lossy(&bytes).into_owned());
    let found = list.and_then(|list| {
        let mut lines = list
            .lines()
            .skip_while(|line| !line.starts_with(&format!("{vendor}  ")))
            .skip(1)
            .take_while(|line| line.starts_with(['\t', '#']));
        let named = lines.find_map(|line| line.strip_prefix(&format!("\t{device}  ")))?;
        // "AD107M [GeForce RTX 4060 Max-Q / Mobile]"
        let inner = named
            .split_once('[')
            .and_then(|(_, rest)| rest.split_once(']'));
        Some(inner.map_or(named, |(inner, _)| inner).to_owned())
    });
    match found {
        Some(model) => format!("{maker} {model}"),
        None => format!("{maker} {device}").trim().to_owned(),
    }
}
