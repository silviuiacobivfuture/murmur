//! What a machine is and how busy it is: for its Human, asked for when somebody
//! looks, and never part of the log or of `Status`.
//!
//! Between machines and to the page these travel as JSON, so that later versions can
//! add to them. Shares are in tenths of a percent and heat in tenths of a degree
//! Celsius, so that everything can be compared exactly. Sizes are in bytes, times in
//! Unix milliseconds.

use murmur_core::Label;
use serde::{Deserialize, Serialize};

use crate::{DiskAsk, DiskScan, Failure, Warning, WarningLimits};

/// The longest that `MachineAsk::Live` may wait.
pub const LIVE_WAIT_MILLIS: u32 = 10_000;
/// Between two live samples, while somebody watches.
pub const LIVE_EVERY_MILLIS: u64 = 2_000;
/// Between two points of the history.
pub const POINT_EVERY_MILLIS: u64 = 60_000;
/// Points that a machine keeps: 24 hours.
pub const MAX_POINTS: usize = 24 * 60;

/// Something about one machine. Without a name it is the one that is asked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MachineAsk {
    #[serde(default)]
    pub machine: Option<Label>,
    pub about: MachineTopic,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MachineTopic {
    Specs,
    /// The newest live sample. It is measured only while somebody asks again and
    /// again.
    Live {
        /// The number of the sample that is there already. Waits for a later one.
        #[serde(default)]
        after: u64,
        #[serde(default)]
        wait_ms: u32,
    },
    History,
    Disk(DiskAsk),
    Warnings,
    SetWarnings(WarningLimits),
}

/// The answer to each of them, in the same order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MachineReply {
    Specs(Specs),
    Live(Live),
    History(Vec<Point>),
    Disk(DiskScan),
    Warnings {
        limits: WarningLimits,
        now: Vec<Warning>,
    },
    /// Only between machines. A client gets `Reply::Failed`.
    Failed(Failure),
}

/// A value, or why there is none. It is never 0 only because nobody knows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Known<T> {
    Is(T),
    Missing(Missing),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Missing {
    /// This kind of system has no such value.
    NotOnThisSystem,
    /// The hardware or its driver does not tell it.
    NotTold,
    /// Only an administrator may read it.
    NeedsRights,
    /// murmur asked, and the system gave an error.
    Failed,
    /// It can say much about the Human, so it needs a PIN in the room.
    NeedsPin,
    /// From a later version.
    #[serde(other)]
    Other,
}

impl Missing {
    pub const fn words(self) -> &'static str {
        match self {
            Self::NotOnThisSystem => "this system does not have it",
            Self::NotTold => "the hardware does not tell it",
            Self::NeedsRights => "only an administrator can read it",
            Self::Failed => "the system gave an error",
            Self::NeedsPin => "the room needs a PIN for this",
            Self::Other => "not available",
        }
    }
}

impl<T> Known<T> {
    pub fn or(value: Option<T>, missing: Missing) -> Self {
        value.map_or(Self::Missing(missing), Self::Is)
    }

    pub const fn value(&self) -> Option<&T> {
        match self {
            Self::Is(value) => Some(value),
            Self::Missing(_) => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Family {
    Linux,
    Macos,
    Windows,
    #[serde(other)]
    Other,
}

/// What changes rarely.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Specs {
    pub family: Family,
    /// Such as "Arch Linux", "macOS" or "Windows 11 Pro".
    pub system: Known<String>,
    pub version: Known<String>,
    pub kernel: Known<String>,
    /// Such as "x86_64".
    pub architecture: String,
    /// The maker and the name of the machine.
    pub model: Known<String>,
    pub cpu: Known<String>,
    pub cores: Known<u32>,
    pub threads: u32,
    pub memory: u64,
    pub gpus: Known<Vec<String>>,
    pub disks: Vec<Disk>,
    /// When the system started.
    pub started: Known<u64>,
    pub has_battery: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiskKind {
    Ssd,
    Hdd,
    #[serde(other)]
    Unknown,
}

/// One that is in this machine or plugged in. Network drives are left out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Disk {
    /// Where its files are, such as "/", "/home" or `C:\`. It names the disk.
    pub place: String,
    pub device: String,
    pub file_system: String,
    pub kind: DiskKind,
    pub removable: bool,
    pub total: u64,
    pub used: u64,
    /// What a program can still write. With `used` it can be less than `total`, since
    /// some systems keep a part for themselves.
    pub available: u64,
    /// Space in `used` that macOS frees by itself when something needs it.
    pub purgeable: Known<u64>,
}

/// How busy the machine is at one moment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Live {
    /// Grows with each sample. It starts again with the daemon.
    pub number: u64,
    pub at: u64,
    /// The time that the shares and speeds are about.
    pub over_ms: u64,
    pub cpu: Cpu,
    pub memory: Memory,
    pub swap: Swap,
    pub disks: Vec<Disk>,
    pub disk_speed: Known<Speed>,
    pub nets: Vec<Net>,
    pub heat: Known<Vec<Heat>>,
    pub battery: Known<Battery>,
    pub gpus: Known<Vec<Gpu>>,
    /// Those that use the most CPU or memory, the busiest first.
    pub processes: Known<Vec<Process>>,
    /// Each agent with everything that its Claude started.
    pub agents: Known<Vec<AgentLoad>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cpu {
    /// Of all cores together, at most 1000.
    pub all: u16,
    pub cores: Vec<u16>,
    /// Over 1, 5 and 15 minutes, in hundredths. It is busy at 100 for each thread.
    pub load: Known<[u32; 3]>,
    pub megahertz: Known<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Pressure {
    Normal,
    Warning,
    Critical,
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Memory {
    pub total: u64,
    /// `total` without `available`.
    pub used: u64,
    /// What programs can still get, with the part of the cache that can go.
    pub available: u64,
    /// Files that the system keeps in memory to be quick.
    pub cached: Known<u64>,
    /// What macOS says itself about how short memory is.
    pub pressure: Known<Pressure>,
    /// The share of time in which programs on Linux waited for memory.
    pub stalled: Known<u16>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SwapKind {
    /// On a disk.
    Swap,
    /// Compressed, in memory.
    Zram,
    /// The name on Windows.
    PageFile,
    #[serde(other)]
    Other,
}

impl SwapKind {
    pub const fn words(self) -> &'static str {
        match self {
            Self::Swap | Self::Other => "swap",
            Self::Zram => "zram",
            Self::PageFile => "page file",
        }
    }
}

/// Memory that the system moved elsewhere.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Swap {
    /// The name that people know it by on this system.
    pub kind: SwapKind,
    /// Empty if there is none. Usually there is one.
    pub places: Vec<SwapPlace>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SwapPlace {
    pub kind: SwapKind,
    pub total: u64,
    pub used: u64,
}

/// In bytes for each second.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Speed {
    /// Read from a disk, or received from a network.
    pub read: u64,
    pub written: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Net {
    pub name: String,
    /// A real network card. What goes through a VPN also goes through one of these,
    /// so only these are added up.
    pub is_real: bool,
    pub speed: Speed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Heat {
    pub name: String,
    pub now: i32,
    /// From here on the system calls it hot.
    pub high: Option<i32>,
    /// From here on the hardware protects itself.
    pub critical: Option<i32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Charging {
    Charging,
    Discharging,
    Full,
    /// Plugged in, and the system does not charge it.
    Idle,
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Battery {
    pub charge: u16,
    pub state: Charging,
    /// What it holds today, of what it held when it was new.
    pub health: Known<u16>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Gpu {
    pub name: String,
    pub busy: Known<u16>,
    pub memory: Known<u64>,
    pub memory_used: Known<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Process {
    pub id: u32,
    /// Only its name, never what it was started with.
    pub name: String,
    /// Of all cores together.
    pub cpu: u16,
    pub memory: u64,
    /// The agent that it belongs to.
    pub agent: Option<Label>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentLoad {
    pub agent: Label,
    pub cpu: u16,
    pub memory: u64,
    pub processes: u32,
}

/// One minute of the history.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Point {
    pub at: u64,
    pub cpu: u16,
    pub memory: u16,
    pub swap: u16,
    /// The hottest sensor, if there is one.
    pub heat: Option<i32>,
    pub net: Speed,
    pub disk: Option<Speed>,
    /// How full the fullest disk is.
    pub disk_full: u16,
}
