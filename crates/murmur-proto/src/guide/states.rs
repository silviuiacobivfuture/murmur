//! What setup can meet, in the words that every screen and the log use. The list with all
//! of its sub-paths is in docs/ARCHITECTURE.md, "Setup in three steps".

use serde::{Deserialize, Serialize};

use crate::LogLevel;

/// Names go into files, so they stay.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SetupState {
    NoTailscale,
    /// Its service does not answer.
    TailscaleDown,
    /// murmur tried to install it, after a yes.
    InstallFailed,
    SignedOut,
    /// It was refused, or nobody finished it.
    SignInFailed,
    TailscaleOff,
    /// An administrator of the net has to let this machine in.
    WaitsForNet,
    /// It is signed in, and the net does not reach it.
    NoInternet,
    /// Tailscale is on another net than the one that is wanted.
    OtherNet,
    OnNet,
    /// murmur may not write its folder, or something else that it needs is refused.
    NoRights,
    OldVersion,
    RunsAlready,
    /// Other machines of the Human have murmur.
    RoomElsewhere,
    NoneFound,
    InRoom,
    NoClaude,
    NoPlugin,
    NoAgent,
    Silent,
    Answered,
    Stopped,
}

/// Where setup in a terminal notes what it met, one name in each line, in the data folder.
/// murmur may not run yet, so its daemon takes them into the log later.
pub const SETUP_LOG: &str = "setup-log";

/// What it is, why it matters, and what to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SetupWords {
    pub what: &'static str,
    pub why: &'static str,
    pub fix: &'static str,
}

impl SetupState {
    pub const ALL: [Self; 22] = [
        Self::NoTailscale,
        Self::TailscaleDown,
        Self::InstallFailed,
        Self::SignedOut,
        Self::SignInFailed,
        Self::TailscaleOff,
        Self::WaitsForNet,
        Self::NoInternet,
        Self::OtherNet,
        Self::OnNet,
        Self::NoRights,
        Self::OldVersion,
        Self::RunsAlready,
        Self::RoomElsewhere,
        Self::NoneFound,
        Self::InRoom,
        Self::NoClaude,
        Self::NoPlugin,
        Self::NoAgent,
        Self::Silent,
        Self::Answered,
        Self::Stopped,
    ];

    /// From the code of an error about the net, and what Tailscale calls its state.
    pub fn of_net(code: &str, state: &str) -> Option<Self> {
        Some(match (code, state) {
            ("tailnet.not_installed", _) => Self::NoTailscale,
            ("tailnet.service_down" | "tailnet.timed_out", _) => Self::TailscaleDown,
            ("tailnet.not_connected", "Stopped") => Self::TailscaleOff,
            ("tailnet.not_connected", "NeedsMachineAuth") => Self::WaitsForNet,
            ("tailnet.not_connected", "Starting" | "NoState") => Self::TailscaleDown,
            ("tailnet.not_connected", _) => Self::SignedOut,
            ("tailnet.denied", _) => Self::NoRights,
            _ => return None,
        })
    }

    /// As it is in `SETUP_LOG` and in what a record of the log is about.
    pub fn name(self) -> String {
        let name = serde_json::to_value(self).ok();
        let name = name.and_then(|name| name.as_str().map(String::from));
        name.unwrap_or_default()
    }

    /// Nothing for what this version does not know, so that no other text gets into the log.
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|state| state.name() == name)
    }

    /// Whether murmur can work on the net in this state.
    pub fn is_on_net(self) -> bool {
        matches!(self, Self::OnNet | Self::NoInternet)
    }

    pub fn level(self) -> LogLevel {
        match self {
            Self::OnNet
            | Self::RunsAlready
            | Self::RoomElsewhere
            | Self::NoneFound
            | Self::InRoom
            | Self::NoAgent
            | Self::Answered
            | Self::Stopped => LogLevel::Info,
            _ => LogLevel::Warning,
        }
    }

    pub fn words(self) -> SetupWords {
        let (what, why, fix) = match self {
            Self::NoTailscale => (
                "Tailscale is not installed on this machine.",
                "murmur reaches your other machines through Tailscale.",
                "Install Tailscale, and sign in with the same account as on your other machines.",
            ),
            Self::TailscaleDown => (
                "Tailscale does not answer on this machine.",
                "Its service does not run, or it starts now.",
                "Start the service of Tailscale.",
            ),
            Self::InstallFailed => (
                "Tailscale could not be installed on this machine.",
                "A step of the installation failed.",
                "Install it from https://tailscale.com/download. Then run `murmur setup` again.",
            ),
            Self::SignedOut => (
                "Tailscale is not signed in on this machine.",
                "Without it, this machine is on no net.",
                "Sign in with the same account as on your other machines.",
            ),
            Self::SignInFailed => (
                "This machine could not sign in to the net.",
                "The server refused it, or nobody finished it in time.",
                "Run `murmur setup` again. If it fails again, ask the person who runs the net.",
            ),
            Self::TailscaleOff => (
                "Tailscale is turned off on this machine.",
                "It is signed in, but it connects to no machine.",
                "Turn Tailscale on.",
            ),
            Self::WaitsForNet => (
                "The net did not let this machine in yet.",
                "An administrator of the net must approve it.",
                "Ask the administrator of the net to approve this machine.",
            ),
            Self::NoInternet => (
                "This machine is signed in, but the net does not reach it now.",
                "It probably has no connection to the Internet. Your other machines cannot be found.",
                "Connect this machine to the Internet.",
            ),
            Self::OtherNet => (
                "This machine is on another net.",
                "murmur works only between machines on the same net.",
                "Change the net in Tailscale. Everything that uses the net of now then stops, such as SSH.",
            ),
            Self::OnNet => ("This machine is on the net.", "", ""),
            Self::NoRights => (
                "This machine does not let murmur do something that it needs.",
                "Your account does not have the rights for it.",
                "Run `murmur doctor`. It names what is missing, and the command for it.",
            ),
            Self::OldVersion => (
                "An older version of murmur runs in the background.",
                "The new version is installed, but it did not start yet.",
                "Run `murmur service restart`.",
            ),
            Self::RunsAlready => ("murmur runs on this machine already.", "", ""),
            Self::RoomElsewhere => (
                "murmur runs on other machines of yours.",
                "With your password, this machine becomes one of them.",
                "Log in there. Create a new room only if you want to keep this machine apart.",
            ),
            Self::NoneFound => (
                "No other machine of yours with murmur was found.",
                "This is your first machine, or the others are off.",
                "Create a room. If you have one already, turn on a machine that is in it.",
            ),
            Self::InRoom => ("This machine is in a room.", "", ""),
            Self::NoClaude => (
                "Claude Code is not installed on this machine.",
                "An agent is a Claude session, so this machine can have no agents.",
                "Install Claude Code.",
            ),
            Self::NoPlugin => (
                "Claude Code does not know murmur on this machine.",
                "Without the plugin, a Claude session cannot become an agent.",
                "Run `murmur plugin install`.",
            ),
            Self::NoAgent => (
                "No agent is in the room.",
                "An agent is a Claude session that can send and get messages in the room.",
                "Start your first agent.",
            ),
            Self::Silent => (
                "The agent did not answer yet.",
                "It works, it waits for you, or its Claude session is closed.",
                "Look at its window. If it does nothing, type something in it once.",
            ),
            Self::Answered => ("The first agent answered. Your room works.", "", ""),
            Self::Stopped => (
                "Setup was stopped before its end.",
                "What was done stays done.",
                "Run `murmur setup` again. It goes on at that step.",
            ),
        };
        SetupWords { what, why, fix }
    }
}

#[cfg(test)]
#[path = "states_tests.rs"]
mod tests;
