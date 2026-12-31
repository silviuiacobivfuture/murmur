//! What can go wrong when murmur looks for who gets a message.

use std::fmt;

use murmur_core::Diagnostic;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RouteError {
    Empty,
    Nobody,
    NoClaude,
    /// What Claude Code said.
    Failed(String),
}

impl fmt::Display for RouteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => f.write_str("there is nothing to send"),
            Self::Nobody => f.write_str("no agent can get this message"),
            Self::NoClaude => f.write_str("murmur cannot choose who gets a message here"),
            Self::Failed(why) => write!(f, "Claude did not choose who gets it: {why}"),
        }
    }
}

impl std::error::Error for RouteError {}

impl Diagnostic for RouteError {
    fn code(&self) -> &'static str {
        match self {
            Self::Empty => "route.empty",
            Self::Nobody => "route.nobody",
            Self::NoClaude => "route.no_claude",
            Self::Failed(_) => "route.failed",
        }
    }

    fn why(&self) -> String {
        match self {
            Self::Empty => "the message has no text and no files",
            Self::Nobody => "none of your rooms on this machine has an agent that takes messages",
            Self::NoClaude => "a small Claude on this machine chooses, and murmur has none to ask",
            Self::Failed(_) => "murmur asks Claude Code on this machine, with your login",
        }
        .into()
    }

    fn fix(&self) -> String {
        match self {
            Self::Empty => "write something or attach a file",
            Self::Nobody => "type `/murmur` in a Claude Code session, then try again",
            Self::NoClaude => "choose the agent yourself",
            Self::Failed(_) => {
                "choose the agent yourself; if it repeats, run `claude update` and `claude` there"
            }
        }
        .into()
    }
}
