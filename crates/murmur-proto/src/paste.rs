//! Files that are being fetched for this machine's clipboard.

use std::{fmt, path::PathBuf};

use murmur_core::Label;
use serde::{Deserialize, Serialize};

/// What to put on this machine's clipboard.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Pasted {
    Text(String),
    /// Copies of the shared files and folders on this machine.
    Files(Vec<PathBuf>),
    /// Texts, joined, and files. Most programs take only one of the two from one paste.
    Both {
        text: String,
        files: Vec<PathBuf>,
    },
}

/// Text on a clipboard can be a secret.
impl fmt::Debug for Pasted {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Text(_) => f.write_str("Text(..)"),
            Self::Files(files) => f.debug_tuple("Files").field(files).finish(),
            Self::Both { files, .. } => f.debug_tuple("Both").field(files).finish(),
        }
    }
}

/// The paste that is going on, or that was interrupted by a lost connection, a
/// restart or a power cut.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PasteInfo {
    /// The machine where it was copied.
    pub from: Label,
    /// Names chosen there, with `/` at the end for folders.
    pub names: Vec<String>,
    /// Bytes that are here already.
    pub done: u64,
    pub total: u64,
    /// In Unix milliseconds.
    pub started: u64,
    pub state: PasteState,
    /// Whether something else was copied since.
    pub is_old: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PasteState {
    Running,
    /// It was interrupted and can continue now, if the Human wants it to.
    Ready,
    /// It was interrupted, and no machine that has the rest is online.
    Waiting,
}

impl PasteInfo {
    /// Zero for an empty total, so that nothing is divided by zero.
    pub fn percent(&self) -> u8 {
        let percent = u128::from(self.done) * 100;
        let percent = percent.checked_div(self.total.into()).unwrap_or(0);
        u8::try_from(percent.min(100)).unwrap_or(100)
    }
}
