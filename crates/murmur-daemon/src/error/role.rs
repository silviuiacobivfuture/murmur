//! What can go wrong with the parts that only one machine or agent can have.

use std::fmt;

use murmur_core::{Address, Diagnostic, Label};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RoleError {
    Waiting,
    Denied,
    Expired,
    ReceiverAway(Label),
    HolderAway(Label),
    NotYours,
    Outdated(Label),
    Failed,
    Unable(Label),
    Taken(Label),
    Unknown,
    Held(Label),
    NotHere,
    MainStandingIn(Label),
    MainAway(Label),
    MainNotInSession(Label),
    MainElsewhere(Label),
    OrchestratorAway(Address),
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
    PairElsewhere(Label),
}

impl RoleError {
    /// Code, message, reason and fix.
    fn parts(&self) -> (&'static str, String, &'static str, &'static str) {
        match self {
            Self::Waiting => (
                "role.waiting",
                "this role is already waiting for your answer".into(),
                "there can be one request to move it at a time",
                "accept or refuse that one first",
            ),
            Self::Denied => (
                "role.denied",
                "you refused to move this role".into(),
                "one refusal on either machine ends the request",
                "ask again if that was a mistake",
            ),
            Self::Expired => (
                "role.expired",
                "nobody accepted this in time".into(),
                "a request to move a role is open for 10 minutes",
                "ask again when you can accept it on both machines",
            ),
            Self::ReceiverAway(name) => (
                "role.receiver_away",
                format!("{name} cannot be reached"),
                "a machine that is away cannot take a role",
                "switch it on, or choose another machine",
            ),
            Self::HolderAway(name) => (
                "role.holder_away",
                format!("{name}, which has this role, cannot be reached"),
                "it has to give the role up itself",
                "wait until it is back, or until another machine stands in",
            ),
            Self::NotYours => (
                "role.not_yours",
                "only your own machines can have this role".into(),
                "the other machine belongs to another Human",
                "choose one of your machines",
            ),
            Self::Outdated(name) => (
                "role.outdated",
                format!("murmur on {name} is too old for this"),
                "it does not know of roles yet",
                "run `murmur update --everywhere`",
            ),
            Self::Failed => (
                "role.failed",
                "the role did not move".into(),
                "the new machine did not report in, so nothing changed",
                "try again, or look at `murmur status` on that machine",
            ),
            Self::Unable(name) => (
                "role.unable",
                format!("{name} cannot serve the page"),
                "its page did not start there",
                "look at `murmur status` on that machine, or choose another one",
            ),
            Self::Taken(name) => (
                "role.taken",
                format!("{name} tried to take a role from this machine"),
                "you did not accept that here, so everything stayed as it was",
                "ask for it again if it was you; otherwise remove that machine",
            ),
            Self::Unknown => (
                "role.unknown",
                "this request is not open any more".into(),
                "it was answered, withdrawn or replaced",
                "ask again if the role still has to move",
            ),
            Self::Held(name) => (
                "role.held",
                format!("{name} already has this role"),
                "there is nothing to move",
                "choose another machine",
            ),
            Self::NotHere => (
                "role.not_here",
                "this machine has no part in this request".into(),
                "only the machine that has the role and the one that gets it can accept",
                "answer it there, or on the page or phone",
            ),
            Self::MainStandingIn(name) => (
                "main.standing_in",
                format!("{name} stands in for the main machine"),
                "the main machine was away for too long",
                "nothing; it asks for the role once it is back",
            ),
            Self::MainAway(name) => (
                "main.away",
                format!("the main machine {name} cannot be reached"),
                "it is off, asleep, or not on the network",
                "wait a moment; another machine takes over",
            ),
            Self::MainNotInSession(name) => (
                "main.not_in_session",
                format!("the main machine {name} is not in this session"),
                "it can only show sessions that it is in",
                "join this session there with `murmur join`",
            ),
            Self::MainElsewhere(name) => (
                "main.elsewhere",
                format!("{name} serves the page"),
                "only the main machine does",
                "open it there, or make this machine the main one",
            ),
            Self::OrchestratorAway(name) => (
                "orchestrator.away",
                format!("the orchestrator {name} is away"),
                "it ended, or its machine cannot be reached",
                "choose another one, start a new one, or wait",
            ),
            Self::StartNotAllowed(name) => (
                "start.not_allowed",
                format!("{name} does not let others start a Claude"),
                "you have to allow this once on the machine itself",
                "allow it in the settings there",
            ),
            Self::StartOutdated => (
                "start.outdated",
                "there is a new orchestrator already".into(),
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
                "it is gone, or no agent of this session worked in it",
                "choose another folder",
            ),
            Self::Silent => (
                "start.silent",
                "the new Claude did not report in".into(),
                "it was ended after 90 seconds",
                "try again, or start `murmur claude` there yourself",
            ),
            Self::Running => (
                "start.running",
                "a new orchestrator is already starting".into(),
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
                "set a PIN for this session, then start it again",
            ),
            Self::StartOtherPin(session) => (
                "start.other_pin",
                format!("this needs the PIN of the session {session} as well"),
                "it applies to the whole machine, and each session there has its own PIN",
                "do the same in that session too, within 10 minutes",
            ),
            Self::PairElsewhere(name) => (
                "web.pair_there",
                format!("make the code on {name}, which serves the page"),
                "without a PIN, a program here could let a phone in",
                "run `murmur web pair` there, or set a PIN to do it on any machine",
            ),
            Self::StartUnsupported => (
                "start.unsupported",
                "murmur cannot start a Claude on this machine".into(),
                "so far this is proven only on Linux with systemd",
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
