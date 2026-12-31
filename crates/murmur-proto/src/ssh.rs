//! Reaching a machine of this Human by SSH, and running one command there for an
//! agent.
//!
//! Between machines these travel as JSON inside `PeerWork::Ssh`.

use std::net::IpAddr;

use murmur_core::Label;
use serde::{Deserialize, Serialize};

use crate::{Change, EntryId, Failure, Secret, SshProblem, TerminalAsk, TerminalReply};

/// How long the server takes the key of one connection.
pub const SSH_SECONDS: u32 = 60;
/// How long a command of an agent may take.
pub const RUN_SECONDS: u32 = 600;
/// Of what a command says, on each of its two ways. The middle of more is left out.
pub const RUN_BYTES: usize = 32 * 1024;
/// The longest that `SshAsk::Result` waits.
pub const RUN_WAIT_MILLIS: u32 = 20_000;

/// About the Human's own machines only. `machine` is never the one that answers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "ask", rename_all = "snake_case")]
pub enum SshAsk {
    /// How things are there. `Reply::Ssh`.
    Look { machine: Label },
    /// Lets one new connection in. `Reply::SshAccess`.
    Connect {
        machine: Label,
        /// `ssh-ed25519 …`, made for this connection only.
        key: String,
    },
    /// The connection is there or failed, so its key goes at once.
    Close { machine: Label, id: String },
    /// Whether murmur may let connections and commands of agents in there.
    Allow {
        machine: Label,
        allowed: bool,
        /// Where its SSH server listens. `None` keeps what is known.
        #[serde(default)]
        port: Option<u16>,
        /// The PIN before the present one, see `SshInfo::is_paused`.
        #[serde(default)]
        before: Option<Secret>,
        /// The password of the room, for the first yes from another machine. It also
        /// does instead of `before`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        password: Option<Secret>,
    },
    /// What came of a command that an agent asked for. Only on the machine where it
    /// asked. `Reply::Ran`.
    Result {
        id: EntryId,
        #[serde(default)]
        wait_ms: u32,
    },
    /// Opens a terminal that connects to `machine`.
    Window {
        machine: Label,
        /// Where the Human sits. `None` is this machine.
        #[serde(default)]
        on: Option<Label>,
    },
    /// A terminal of `machine` in the page, which alone may ask. It can also be the
    /// machine that answers. `Reply::Terminal`.
    Terminal { machine: Label, act: TerminalAsk },
}

/// Answers `SshAsk::Look`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SshInfo {
    pub machine: Label,
    /// As seen from here.
    pub address: Option<IpAddr>,
    pub user: String,
    pub port: u16,
    /// Such as `ssh-ed25519 AAAA…`.
    pub host_keys: Vec<String>,
    /// What the server calls itself. `None` if none answers.
    pub server: Option<String>,
    /// `linux`, `macos` or `windows`.
    pub system: String,
    /// The Human said yes once for this machine.
    pub allowed: bool,
    /// The PIN of the room is not the one of that yes, so it does not count now.
    pub is_paused: bool,
    /// Why `Connect` cannot work there.
    pub problem: Option<Failure>,
}

/// Answers `SshAsk::Connect`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SshAccess {
    /// For `SshAsk::Close`.
    pub id: String,
    pub address: IpAddr,
    pub user: String,
    pub port: u16,
    pub host_keys: Vec<String>,
    /// For how long the key is good.
    pub seconds: u32,
}

/// Answers `SshAsk::Result`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Ran {
    /// The Human has not answered.
    Waiting,
    Refused,
    Running,
    Done(RunResult),
    /// It was allowed, and never ran or its result is gone.
    Failed {
        failure: Failure,
    },
}

/// Untrusted, since programs wrote it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunResult {
    /// `None` if it was ended from outside.
    pub code: Option<i32>,
    pub output: String,
    pub errors: String,
    /// Something in the middle was left out.
    pub is_cut: bool,
    /// It took longer than `RUN_SECONDS`.
    pub too_long: bool,
    pub millis: u64,
}

/// What one machine asks another. `Connect`, `Run` and what `TerminalAsk::needs_pin` says
/// need a proof, see `PeerAsked`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PeerSsh {
    Look,
    Connect {
        key: String,
    },
    Close {
        id: String,
    },
    /// The Human says yes to this request now. The command begins when that yes is in
    /// the log. With all of what they saw, since whoever signed the request can have
    /// signed another one with the same ID.
    Run {
        id: EntryId,
        change: Change,
    },
    Result {
        id: EntryId,
        wait_ms: u32,
    },
    Window {
        machine: Label,
    },
    Terminal(TerminalAsk),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PeerSshReply {
    Done,
    Info(SshInfo),
    Access(SshAccess),
    Ran(Ran),
    Terminal(TerminalReply),
    Failed(SshProblem),
}
