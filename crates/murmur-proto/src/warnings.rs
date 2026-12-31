//! When a machine warns its Human about itself.

use serde::{Deserialize, Serialize};

/// When a machine warns. Each kind can be turned off.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct WarningLimits {
    /// Less than this share of a disk is free, and less than `disk_bytes`. 0 is off.
    pub disk: u16,
    pub disk_bytes: u64,
    /// A sensor is as hot as the system allows.
    pub heat: bool,
    /// Less than this share of the memory is available. 0 is off.
    pub memory: u16,
}

impl Default for WarningLimits {
    fn default() -> Self {
        Self {
            disk: 100,
            disk_bytes: 50_000_000_000,
            heat: true,
            memory: 50,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Warning {
    pub kind: WarningKind,
    /// The disk or the sensor. Empty for memory.
    pub about: String,
    pub since: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WarningKind {
    DiskFull,
    TooHot,
    MemoryShort,
    #[serde(other)]
    Other,
}
