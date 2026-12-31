//! What fills a disk. A scan runs on the machine that has the disk, and its result
//! is asked for level by level. It reads names and sizes, and never contents.

use serde::{Deserialize, Serialize};

use crate::room::is_false;

/// The most parts in one answer. The largest come first.
pub const MAX_PARTS: usize = 500;
/// The most levels in one answer.
pub const MAX_LEVELS: u8 = 4;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiskAsk {
    /// Starts a scan. `None` is the disk with the Human's own files.
    Scan {
        #[serde(default)]
        place: Option<String>,
    },
    Stop,
    /// How far the scan is, and a part of what the last one found.
    Show {
        /// Which result, by its place. `None` is the newest.
        #[serde(default)]
        place: Option<String>,
        /// The names on the way from there down. Empty is the top.
        #[serde(default)]
        under: Vec<String>,
        /// Levels below that one, from 1 to `MAX_LEVELS`.
        #[serde(default = "two")]
        levels: u8,
        /// Waits up to this long while a scan runs.
        #[serde(default)]
        wait_ms: u32,
    },
}

const fn two() -> u8 {
    2
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiskScan {
    pub running: Option<Progress>,
    /// The places that have a result, the newest first.
    pub places: Vec<String>,
    pub found: Option<Found>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Progress {
    pub place: String,
    pub since: u64,
    pub files: u64,
    pub size: u64,
    /// How much there is to find, for a whole disk. It shows how far the scan is.
    pub of: Option<u64>,
}

/// How sizes were measured.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Measure {
    /// The space that files take on the disk. Files with several names count once.
    OnDisk,
    /// Their length. Files with several names count for each, and compressed ones in
    /// full. So on Windows, since only the system knows more.
    Length,
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Found {
    pub place: String,
    /// When the scan ended, and how long it took.
    pub at: u64,
    pub took_ms: u64,
    pub measure: Measure,
    /// What the system says is used on the whole disk. `None` for a folder.
    pub used: Option<u64>,
    /// The part of the tree that was asked for.
    pub part: Part,
    /// Folders that murmur may not read, in all. Their contents are in `rest`.
    pub unreadable: u64,
    /// Some of them.
    pub unreadable_places: Vec<String>,
    /// Kinds of things that people know, for the whole scan, the largest first.
    pub groups: Vec<Group>,
}

impl Found {
    /// Used on the disk and not found: folders that cannot be read, snapshots, and
    /// what the file system needs itself. Only at the top.
    pub fn rest(&self, all: u64) -> Option<u64> {
        self.used.map(|used| used.saturating_sub(all))
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Part {
    pub name: String,
    pub size: u64,
    /// Files in it, at any depth.
    pub files: u64,
    #[serde(default, skip_serializing_if = "is_false")]
    pub is_file: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<GroupKind>,
    /// Nothing in it could be read.
    #[serde(default, skip_serializing_if = "is_false")]
    pub unreadable: bool,
    /// The largest things in it. What is missing from `size` is smaller.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<Part>,
    /// There is more in it to ask for.
    #[serde(default, skip_serializing_if = "is_false")]
    pub more: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GroupKind {
    /// What a compiler made, and can make again.
    Builds,
    /// Libraries that a project loaded, such as `node_modules`.
    Libraries,
    Caches,
    /// Docker, Podman and the like.
    Containers,
    Downloads,
    Trash,
    Logs,
    Murmur,
    /// The operating system and its programs.
    System,
    #[serde(other)]
    Other,
}

impl GroupKind {
    pub const fn words(self) -> &'static str {
        match self {
            Self::Builds => "Build outputs",
            Self::Libraries => "Loaded libraries",
            Self::Caches => "Caches",
            Self::Containers => "Containers",
            Self::Downloads => "Downloads",
            Self::Trash => "Trash",
            Self::Logs => "Logs",
            Self::Murmur => "murmur",
            Self::System => "System and programs",
            Self::Other => "Other",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Group {
    pub kind: GroupKind,
    pub size: u64,
    /// How many folders of this kind there are.
    pub count: u64,
    /// The largest ones, by their way from the place of the scan.
    pub largest: Vec<(String, u64)>,
}
