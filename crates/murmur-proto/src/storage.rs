//! What a machine stores, and small copies of its pictures.

use serde::{Deserialize, Serialize};

/// How much history a machine keeps. `None` means no limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Limits {
    /// Newest messages to keep for each recipient.
    pub messages: Option<u32>,
    pub clips: Option<u32>,
    /// Bytes for all messages and clips together, without files.
    pub bytes: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Storage {
    /// Messages and clips that can still be read, and the bytes they use.
    pub kept: u64,
    pub bytes: u64,
    pub disk_free: u64,
    pub disk_total: u64,
    pub limits: Limits,
    /// Bytes that files from other machines use.
    #[serde(default)]
    pub received: u64,
    #[serde(default)]
    pub files: FileLimits,
}

/// How much this machine takes in the way of files from other machines.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileLimits {
    /// Bytes that all of them may use together.
    pub space: u64,
    /// The largest file, in bytes, that is fetched before anyone asks for it.
    pub automatic: u64,
}

impl Default for FileLimits {
    fn default() -> Self {
        const GB: u64 = 1_000_000_000;
        Self {
            space: 10 * GB,
            automatic: GB,
        }
    }
}

/// A picture made small, as PNG or JPEG.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    /// In Base64.
    pub data: String,
}
