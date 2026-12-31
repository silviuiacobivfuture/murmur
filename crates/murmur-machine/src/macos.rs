//! What small programs of macOS say. The code is the same on every system, so that
//! its samples are tested everywhere.
#![cfg_attr(not(target_os = "macos"), allow(dead_code))]

use murmur_proto::{Battery, Charging, Known, Missing, Pressure};

use crate::share;

/// Files in memory, from `vm_stat`.
pub(crate) fn cached(vm_stat: &str) -> Option<u64> {
    let head = vm_stat.lines().next()?;
    let page: u64 = head
        .split_once("page size of ")?
        .1
        .split_whitespace()
        .next()?
        .parse()
        .ok()?;
    let line = vm_stat
        .lines()
        .find_map(|line| line.strip_prefix("File-backed pages:"))?;
    let pages: u64 = line.trim().trim_end_matches('.').parse().ok()?;
    Some(pages * page)
}

/// From `sysctl -n kern.memorystatus_vm_pressure_level`.
pub(crate) fn pressure(level: &str) -> Option<Pressure> {
    match level.trim() {
        "1" => Some(Pressure::Normal),
        "2" => Some(Pressure::Warning),
        "4" => Some(Pressure::Critical),
        _ => None,
    }
}

/// From `ioreg -rn AppleSmartBattery`. `None` on a Mac without one.
pub(crate) fn battery(ioreg: &str) -> Option<Battery> {
    let field = |wanted: &str| {
        let named = format!("\"{wanted}\" = ");
        let line = ioreg.lines().find_map(|line| {
            let line = line.trim_start_matches([' ', '|']);
            line.strip_prefix(&named)
        });
        line.map(str::trim)
    };
    let number = |wanted: &str| field(wanted)?.parse::<u64>().ok();
    let is = |wanted: &str| field(wanted) == Some("Yes");
    let charge = share(number("CurrentCapacity")?, number("MaxCapacity")?);
    // On Apple's own chips `MaxCapacity` is always 100.
    let full = number("AppleRawMaxCapacity").or_else(|| number("MaxCapacity"));
    let health = match (full, number("DesignCapacity")) {
        (Some(full), Some(design)) if design > 0 => Known::Is(share(full, design)),
        _ => Known::Missing(Missing::NotTold),
    };
    Some(Battery {
        charge,
        state: match () {
            () if is("IsCharging") => Charging::Charging,
            () if is("FullyCharged") => Charging::Full,
            () if is("ExternalConnected") => Charging::Idle,
            () => Charging::Discharging,
        },
        health,
    })
}
