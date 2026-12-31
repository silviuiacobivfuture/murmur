//! What Windows says in PowerShell. As with macOS, the code is tested everywhere.
#![cfg_attr(not(windows), allow(dead_code))]

use murmur_proto::{Battery, Charging, Known, Missing};

use crate::share;

/// Prints the charge in percent and the state as a number, once for each battery.
pub(crate) const BATTERY: &str = "Get-CimInstance Win32_Battery | ForEach-Object { \
     \"$($_.EstimatedChargeRemaining) $($_.BatteryStatus)\" }";

pub(crate) fn battery(said: &str) -> Option<Battery> {
    let line = said.lines().find(|line| !line.trim().is_empty())?;
    let mut fields = line.split_whitespace();
    let charge = fields.next()?.parse().ok()?;
    Some(Battery {
        charge: share(charge, 100),
        state: match fields.next()? {
            "3" => Charging::Full,
            // Low and critical, so not plugged in.
            "1" | "4" | "5" => Charging::Discharging,
            "2" => Charging::Idle,
            "6" | "7" | "8" | "9" => Charging::Charging,
            _ => Charging::Unknown,
        },
        // It would need an administrator's report.
        health: Known::Missing(Missing::NeedsRights),
    })
}
