//! What can go wrong with the lead, and with starting one.

use std::fmt;

use murmur_core::{Address, Diagnostic, Label};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RoleError {
    ReceiverAway(Label),
    Outdated(Label),
    LeadAway(Address),
    StartNotAllowed(Label),
    StartOutdated,
    ClaudeMissing,
    PluginMissing,
    NotLoggedIn,
    Folder,
    Silent,
    Running,
    Untrusted,
    ClaudeFailed(String),
    StartNeedsPin,
    StartUnsupported,
    StartOtherPin(Label),
}

impl RoleError {
    /// Code, message, reason and fix.
    fn parts(&self) -> (&'static str, String, &'static str, &'static str) {
        match self {
            Self::ReceiverAway(name) => (
                "role.receiver_away",
                format!("{name} cannot be reached"),
                "nothing can start on a machine that is away",
                "switch it on, or choose another machine",
            ),
            Self::Outdated(name) => (
                "role.outdated",
                format!("murmur on {name} is too old for this"),
                "it cannot start an agent for you yet",
                "run `murmur update --everywhere`",
            ),
            Self::LeadAway(name) => (
                "lead.away",
                format!("the lead {name} is away"),
                "it ended, or its machine cannot be reached",
                "nothing; murmur gives the lead to another one",
            ),
            Self::StartNotAllowed(name) => (
                "start.not_allowed",
                format!("{name} does not let others start a Claude"),
                "you have to allow this once for each machine",
                "run `murmur agents allow-start on` there, or add `--on` with its name",
            ),
            Self::StartOutdated => (
                "start.outdated",
                "there is a new lead already".into(),
                "it was chosen after you asked for this one",
                "nothing; look at who leads now",
            ),
            Self::ClaudeMissing => (
                "start.claude_missing",
                "Claude Code was not found".into(),
                "murmur looks for `claude` where your terminal would",
                "install Claude Code on that machine",
            ),
            Self::PluginMissing => (
                "start.plugin_missing",
                "the murmur plugin is not in Claude Code".into(),
                "without it, a Claude cannot take part",
                "run `murmur setup` on that machine",
            ),
            Self::NotLoggedIn => (
                "start.not_logged_in",
                "Claude Code is not logged in".into(),
                "murmur cannot log in for you",
                "run `claude` on that machine and log in",
            ),
            Self::Folder => (
                "start.folder",
                "this folder cannot be used".into(),
                "it is gone, or you did not allow starts in it",
                "choose another folder, or allow this one",
            ),
            Self::Silent => (
                "start.silent",
                "the new Claude did not report in".into(),
                "it was ended after 90 seconds",
                "try again, or start `murmur claude` there yourself",
            ),
            Self::Running => (
                "start.running",
                "a new lead is already starting".into(),
                "there can be one at a time",
                "wait a moment",
            ),
            Self::Untrusted => (
                "start.untrusted",
                "Claude Code does not trust this folder yet".into(),
                "only you can say that it does, in a terminal",
                "run `claude` in that folder once and accept it, or choose another folder",
            ),
            Self::ClaudeFailed(why) => (
                "start.failed",
                format!("Claude Code did not start: {why}"),
                "murmur starts it in the background with `claude --bg`",
                "run `claude` on that machine to see what is wrong",
            ),
            Self::StartNeedsPin => (
                "start.pin_needed",
                "set a PIN first".into(),
                "without one, other programs could allow what the new Claude asks for",
                "set a PIN for this room, then start it again",
            ),
            Self::StartOtherPin(room) => (
                "start.other_pin",
                format!("this needs the PIN of the room {room} as well"),
                "it applies to the whole machine, and each room there has its own PIN",
                "do the same in that room too, within 10 minutes",
            ),
            Self::StartUnsupported => (
                "start.unsupported",
                "murmur cannot start a Claude on this machine".into(),
                "it does not know where its own program is",
                "choose another machine, or run `murmur claude` here yourself",
            ),
        }
    }
}

impl fmt::Display for RoleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.parts().1)
    }
}

impl std::error::Error for RoleError {}

impl Diagnostic for RoleError {
    fn code(&self) -> &'static str {
        self.parts().0
    }

    fn why(&self) -> String {
        self.parts().2.into()
    }

    fn fix(&self) -> String {
        self.parts().3.into()
    }
}
