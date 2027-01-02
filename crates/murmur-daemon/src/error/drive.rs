//! What can go wrong when the Human sets or runs something in an agent.

use std::fmt;

use murmur_core::Diagnostic;

/// Most name the agent or the command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DriveError {
    Offline(String),
    /// Its Claude runs without the part of the plugin that carries orders out.
    NotThere(String),
    /// Neither live nor with a new start.
    OnlyThere(String),
    OnlyLive,
    Working(String),
    Moved(String),
    Unknown {
        agent: String,
        command: String,
    },
    Blocked {
        command: String,
        why: String,
        instead: String,
    },
    WordsNeeded {
        command: String,
        why: String,
    },
    Effort(String),
    TooLong,
    Busy(String),
    SubagentGone(String),
    /// It was asked for a new conversation already.
    FreshWaits(String),
    /// An order for a new conversation that does not count any more.
    FreshGone,
    Lost(String),
    Failed {
        command: String,
        why: String,
    },
}

impl fmt::Display for DriveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Offline(agent) => write!(f, "{agent} is offline"),
            Self::NotThere(agent) => write!(f, "murmur cannot run commands in {agent} now"),
            Self::OnlyThere(agent) => {
                write!(f, "murmur cannot change the model or effort of {agent} now")
            }
            Self::OnlyLive => f.write_str("murmur cannot set subagents of this agent now"),
            Self::Working(agent) => write!(f, "{agent} works, so murmur does not start it again"),
            Self::Moved(agent) => write!(f, "{agent} is in another conversation now"),
            Self::Unknown { agent, command } => write!(f, "{agent} has no command /{command}"),
            Self::Blocked { command, .. } => write!(f, "/{command} cannot run from murmur"),
            Self::WordsNeeded { command, .. } => write!(f, "/{command} needs words after it"),
            Self::Effort(typed) => write!(f, "there is no effort {typed:?}"),
            Self::TooLong => f.write_str("the words after the command are too long"),
            Self::Busy(agent) => write!(f, "too many commands wait for {agent}"),
            Self::SubagentGone(id) => write!(f, "the subagent {id} does not run now"),
            Self::FreshWaits(agent) => write!(f, "{agent} begins a new conversation already"),
            Self::FreshGone => f.write_str("murmur does not wait for this new conversation"),
            Self::Lost(command) => write!(f, "murmur does not know what /{command} did"),
            Self::Failed { command, .. } => write!(f, "Claude Code did not run /{command}"),
        }
    }
}

impl std::error::Error for DriveError {}

impl Diagnostic for DriveError {
    fn code(&self) -> &'static str {
        match self {
            Self::Offline(_) => "drive.offline",
            Self::NotThere(_) => "drive.not_there",
            Self::OnlyThere(_) => "drive.only_there",
            Self::OnlyLive => "drive.only_live",
            Self::Working(_) => "drive.working",
            Self::Moved(_) => "drive.moved",
            Self::Unknown { .. } => "drive.unknown",
            Self::Blocked { .. } => "drive.blocked",
            Self::WordsNeeded { .. } => "drive.words_needed",
            Self::Effort(_) => "drive.effort",
            Self::TooLong => "drive.too_long",
            Self::Busy(_) => "drive.busy",
            Self::SubagentGone(_) => "drive.subagent_gone",
            Self::FreshWaits(_) => "drive.fresh_waits",
            Self::FreshGone => "drive.fresh_gone",
            Self::Lost(_) => "drive.lost",
            Self::Failed { .. } => "drive.failed",
        }
    }

    fn why(&self) -> String {
        match self {
            Self::Blocked { why, .. } | Self::WordsNeeded { why, .. } => return why.clone(),
            Self::Failed { why, .. } if !why.is_empty() => return why.clone(),
            Self::Offline(_) => "a command runs only in a Claude that is open",
            Self::NotThere(_) => {
                "its Claude does not run the part of murmur's plugin that does this. Claude Code \
                 can be too old, or its hooks are off"
            }
            Self::OnlyThere(_) => {
                "murmur did not start it, and its Claude does not run the part of murmur's plugin \
                 that does this"
            }
            Self::OnlyLive => {
                "the Claude of this agent does not run the part of murmur's plugin that does this"
            }
            Self::Working(_) => "a new start would stop what it does now",
            Self::Moved(_) => "somebody began or opened another one in its terminal. Nothing ran",
            Self::Unknown { .. } => "only commands that its Claude lists can run",
            Self::Effort(_) => "the words are low, medium, high, xhigh, max and auto",
            Self::TooLong => "there is a limit of 16 kilobytes",
            Self::Busy(_) => "the agent gets to them one after the other, after its turn",
            Self::SubagentGone(_) => "only one that works can be set",
            Self::FreshWaits(_) => "it happens when the turn of the agent is over",
            Self::FreshGone => {
                "an agent goes to a new conversation only if the Human asked for that in murmur"
            }
            Self::Lost(_) => {
                "the connection to its Claude ended before the result came. murmur does not send \
                 a command two times"
            }
            Self::Failed { .. } => "Claude Code gave no reason",
        }
        .into()
    }

    fn fix(&self) -> String {
        match self {
            Self::Blocked { instead, .. } => return instead.clone(),
            Self::WordsNeeded { command, .. } => {
                return format!("type the words after /{command}");
            }
            Self::Offline(_) => "start the agent again, then try again",
            Self::NotThere(_) => {
                "run `claude update` on that machine. Then restart the agent, or type the command \
                 in its terminal"
            }
            Self::OnlyThere(_) => {
                "type /model or /effort in its terminal, or start it with `murmur claude`"
            }
            Self::OnlyLive => "run `claude update` on that machine, then restart the agent",
            Self::Working(_) => "wait until it is idle, then try again",
            Self::Moved(_) => "look at the chat again, then send the command again",
            Self::Unknown { .. } => {
                "type / to see its commands. To send this as a message, put a space before the /"
            }
            Self::Effort(_) => "use one of these words",
            Self::TooLong => "put the long text into a file and name that file",
            Self::Busy(_) => "wait until some of them are done",
            Self::SubagentGone(_) => "set what all new subagents use in place of it",
            Self::FreshWaits(_) => "wait, or press Escape in its terminal to end its turn",
            Self::FreshGone => "begin it again from the menu of the agent",
            Self::Lost(_) => "look in the work of the agent. If nothing happened, run it again",
            Self::Failed { .. } => "try again, or type the command in the terminal of the agent",
        }
        .into()
    }
}
