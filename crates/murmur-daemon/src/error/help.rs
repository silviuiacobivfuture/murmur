//! What can go wrong when Claude helps to write a text for agents.

use std::fmt;

use murmur_core::{Diagnostic, Label};
use murmur_proto::MAX_HELP_WISH;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HelpError {
    /// Neither here nor on another machine of the Human that is on.
    NoClaude,
    NotLoggedIn,
    /// The wish is empty or too long.
    Wish,
    /// The text or the conversation is too long.
    TooLong,
    /// Only the text of an agent belongs to a folder.
    NoFolder,
    /// The folder is on this machine, which is off or too old.
    Away(Label),
    Busy,
    Stopped,
    /// What Claude Code said.
    Failed(String),
}

impl HelpError {
    /// Code, message, reason and fix.
    fn parts(&self) -> (&'static str, String, &'static str, &'static str) {
        match self {
            Self::NoClaude => (
                "context.no_claude",
                "none of your machines in this room can ask Claude now".into(),
                "Claude Code writes the text, on this machine or another one that is on",
                "install Claude Code here, or write the text yourself",
            ),
            Self::NotLoggedIn => (
                "context.not_logged_in",
                "Claude Code has no login".into(),
                "murmur asks Claude with your login",
                "run `claude` in a terminal and log in, then try again",
            ),
            Self::Wish => (
                "context.wish",
                format!("say in 1 to {MAX_HELP_WISH} characters what you want"),
                "Claude writes the text from your words",
                "write what the agents should know or do",
            ),
            Self::TooLong => (
                "context.help_too_long",
                "the text is too long for Claude to work on".into(),
                "agents could not get a text of that length either",
                "make the text shorter first",
            ),
            Self::NoFolder => (
                "context.no_folder",
                "there is no folder to look at".into(),
                "only an agent has a folder, and it has to exist",
                "ask again without the folder",
            ),
            Self::Away(name) => (
                "context.help_away",
                format!("{name} cannot help now"),
                "the folder of the agent is on that machine, which has to be on and up to date",
                "switch it on, or ask again without the folder",
            ),
            Self::Busy => (
                "context.help_busy",
                "Claude helps with other texts already".into(),
                "a machine runs only a few of them at once",
                "wait for one of them, or stop it",
            ),
            Self::Stopped => (
                "context.help_stopped",
                "the help was stopped".into(),
                "somebody stopped it, or closed what asked for it",
                "ask again when you want it",
            ),
            Self::Failed(why) => (
                "context.help_failed",
                format!("Claude did not write a text: {why}"),
                "murmur asks Claude Code on your machine, with your login",
                "try again; if it repeats, run `claude update` and `claude` there",
            ),
        }
    }
}

impl fmt::Display for HelpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.parts().1)
    }
}

impl std::error::Error for HelpError {}

impl Diagnostic for HelpError {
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
