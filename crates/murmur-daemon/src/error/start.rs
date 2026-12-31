//! What can stop the start of an agent. Those that a lead shares are in `role`.

use std::fmt;

use murmur_core::{Address, Diagnostic, Label};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartError {
    Away(Label),
    NotYours(Label),
    Limit,
    Model,
    Create(String),
    Browse,
    NoDesktop,
    NoTerminal,
    Window(String),
    WindowSilent,
    Closed,
    NoBackground,
    Over,
    Online(Address),
    Offline(Address),
    NotStarted(Address),
    WishUnknown,
    WishLimit,
    // What the Human should know while it goes on.
    InBackground(String),
    LockedScreen,
    TrustThere,
    LoginThere,
}

impl StartError {
    /// Code, message, reason and fix.
    fn parts(&self) -> (&'static str, String, String, &'static str) {
        let (code, message, why, fix) = match self {
            Self::Away(name) => (
                "start.away",
                format!("{name} cannot be reached"),
                "it is off, asleep or not on the network",
                "switch it on, or choose another machine",
            ),
            Self::NotYours(name) => (
                "start.not_yours",
                format!("{name} belongs to another person"),
                "only its owner can start agents there",
                "ask for one, and the owner decides",
            ),
            Self::Limit => (
                "start.limit",
                "too many agents are starting there".into(),
                "a machine starts 4 at a time",
                "wait until one of them has joined, then try again",
            ),
            Self::Model => (
                "start.model",
                "this is no name of a model".into(),
                "a model has letters, digits and a few signs, such as opus",
                "leave the model out, or use a name that Claude Code knows",
            ),
            Self::Create(why) => {
                return (
                    "start.create",
                    "the folder could not be made".into(),
                    why.clone(),
                    "choose a folder that is there, or another name",
                );
            }
            Self::Browse => (
                "start.browse",
                "murmur does not show this folder".into(),
                "it shows folders in the home folder, and no hidden ones",
                "type the whole path of the folder instead",
            ),
            Self::NoDesktop => (
                "start.no_desktop",
                "no window can open on that machine".into(),
                "nobody is logged in at its desktop, or `murmur desktop` does not run",
                "log in there, or start the agent without a window",
            ),
            Self::NoTerminal => (
                "start.no_terminal",
                "murmur found no terminal on that machine".into(),
                "it knows the usual ones, and the one in its settings",
                "run `murmur config set terminal <program>` on that machine",
            ),
            Self::Window(why) => {
                return (
                    "start.window",
                    "the terminal window did not open".into(),
                    why.clone(),
                    "choose another terminal with `murmur config set terminal <program>`",
                );
            }
            Self::WindowSilent => (
                "start.window_silent",
                "the Claude in the window did not join".into(),
                "murmur waited 10 minutes. Claude Code may still ask something there",
                "answer in that window, then type /murmur in it",
            ),
            Self::Closed => (
                "start.closed",
                "Claude ended before it joined".into(),
                "its window was closed, or Claude Code stopped by itself",
                "start it again, and look at the window",
            ),
            Self::NoBackground => (
                "start.no_background",
                "agents need a window on that machine".into(),
                "without one, starting is proven only on Linux with systemd",
                "start it with a window",
            ),
            Self::Over => (
                "start.over",
                "this start is over".into(),
                "it was used, took too long, or murmur was restarted",
                "start the agent again",
            ),
            Self::Online(agent) => (
                "start.online",
                format!("{agent} is there already"),
                "one conversation can be open only once",
                "use it where it is, or stop it first",
            ),
            Self::Offline(agent) => (
                "start.offline",
                format!("{agent} does not run"),
                "its Claude ended",
                "start it again with `murmur agents resume`",
            ),
            Self::NotStarted(agent) => (
                "start.not_started",
                format!("murmur did not start {agent}"),
                "it can end only a Claude that it started itself",
                "close it in its own terminal",
            ),
            Self::WishUnknown => (
                "start.wish_unknown",
                "nobody waits for this agent any more".into(),
                "it was answered, or it is older than a day, or murmur was restarted",
                "nothing; they can ask again",
            ),
            Self::WishLimit => (
                "start.wish_limit",
                "too many agents were asked for".into(),
                "3 can wait for each machine that asks",
                "wait for the owner's answer",
            ),
            Self::InBackground(why) => {
                return (
                    "start.in_background",
                    "it runs without a window".into(),
                    why.clone(),
                    "you can show it in a window later",
                );
            }
            Self::LockedScreen => (
                "start.locked",
                "the screen of that machine is locked".into(),
                "the window opens behind the lock, and Claude works there",
                "unlock it if Claude asks something in the window",
            ),
            Self::TrustThere => (
                "start.trust",
                "Claude Code asks in the window whether you trust the folder".into(),
                "only you can answer that, and murmur never does it for you",
                "accept it in the window, within 10 minutes",
            ),
            Self::LoginThere => (
                "start.login",
                "Claude Code asks in the window for your login".into(),
                "murmur cannot log in for you",
                "log in in the window, within 10 minutes",
            ),
        };
        (code, message, why.into(), fix)
    }
}

impl fmt::Display for StartError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.parts().1)
    }
}

impl std::error::Error for StartError {}

impl Diagnostic for StartError {
    fn code(&self) -> &'static str {
        self.parts().0
    }

    fn why(&self) -> String {
        self.parts().2
    }

    fn fix(&self) -> String {
        self.parts().3.into()
    }
}
