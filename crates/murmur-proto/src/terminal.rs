//! A terminal on a machine of this Human that is shown in the page.
//!
//! The machine that is opened owns it, and runs the shell of its user. No SSH server
//! takes part. Whoever shows it asks for what is new, again and again, and says how
//! much of it has arrived, so nothing is lost if a connection breaks.

use crate::rules::Needs;
use serde::{Deserialize, Serialize};

/// The longest that `TerminalAsk::Read` waits.
pub const TERMINAL_WAIT_MILLIS: u32 = 20_000;
/// Of what the program says, in one answer.
pub const TERMINAL_BYTES: usize = 32 * 1024;
/// Of what the Human types, in one request.
pub const TERMINAL_TYPED: usize = 16 * 1024;
/// Without a key for so long, it wants the PIN again.
pub const TERMINAL_IDLE_SECONDS: u32 = 10 * 60;

/// `Open` and `Renew` need the PIN. The others need the ID, which only the one who
/// opened it gets.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TerminalAsk {
    Open {
        columns: u16,
        rows: u16,
    },
    Read {
        id: String,
        /// How many bytes are there already. They are forgotten here.
        after: u64,
        #[serde(default)]
        wait_ms: u32,
    },
    Write {
        id: String,
        text: String,
    },
    Size {
        id: String,
        columns: u16,
        rows: u16,
    },
    /// The PIN again, after a pause.
    Renew {
        id: String,
    },
    Close {
        id: String,
    },
}

impl TerminalAsk {
    /// Whether the machine wants to see the PIN for it.
    pub const fn needs_pin(&self) -> bool {
        matches!(self, Self::Open { .. } | Self::Renew { .. })
    }

    pub(crate) const fn needs(&self) -> Needs {
        if self.needs_pin() {
            Needs::Login
        } else {
            Needs::Proof
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TerminalReply {
    Opened { id: String, user: String },
    Said(TerminalSaid),
    Done,
}

/// Untrusted, since programs wrote it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalSaid {
    pub text: String,
    /// For the next `after`.
    pub next: u64,
    /// The shell ended, and `text` is the last of it.
    pub ended: bool,
    /// It takes no keys before `Renew`.
    pub locked: bool,
}
