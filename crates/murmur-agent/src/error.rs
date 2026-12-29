use std::fmt;

use murmur_client::ClientError;
use murmur_core::{CoreError, Diagnostic};
use murmur_proto::{Failure, Language, Refused};

use crate::form::example;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgentError {
    Client(ClientError),
    Core(CoreError),
    Refused(Refused),
    /// A text for Plane has the wrong form. Shows a good one in this language.
    Form {
        refused: Refused,
        language: Option<Language>,
    },
    /// Not started by Claude Code, or by a version that does not say which
    /// instance it is.
    NoInstance,
    NotTyped,
    Timeout,
    UnexpectedReply,
    Arguments(String),
    UnknownTool(String),
    MessageId(String),
    Cursor(String),
    Hash(String),
    UnknownSkillOption(String),
    Mcp(String),
    PluginFiles(String),
    ClaudeMissing(String),
    ClaudeFailed {
        command: String,
        detail: String,
    },
}

impl AgentError {
    /// The error in the form all interfaces show.
    pub fn failure(&self) -> Failure {
        match self {
            Self::Client(error) => error.failure(),
            Self::Refused(refused) | Self::Form { refused, .. } => {
                let mut failure = Failure::from(refused);
                if let (Self::Form { language, .. }, Refused::TaskForm(_)) = (self, refused) {
                    let good = example(language.unwrap_or_default());
                    failure.fix += &format!("\nA good example:\n{good}");
                }
                failure
            }
            other => Failure::from(other),
        }
    }

    pub(crate) fn is_not_enabled(&self) -> bool {
        matches!(self, Self::Client(ClientError::Refused(failure)) if failure.code == "agent.not_enabled")
    }
}

impl From<ClientError> for AgentError {
    fn from(error: ClientError) -> Self {
        Self::Client(error)
    }
}

impl From<murmur_core::NameError> for AgentError {
    fn from(error: murmur_core::NameError) -> Self {
        Self::Core(error.into())
    }
}

impl From<Refused> for AgentError {
    fn from(refused: Refused) -> Self {
        Self::Refused(refused)
    }
}

impl From<CoreError> for AgentError {
    fn from(error: CoreError) -> Self {
        Self::Core(error)
    }
}

impl fmt::Display for AgentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Client(error) => error.fmt(f),
            Self::Core(error) => error.fmt(f),
            Self::Refused(refused) | Self::Form { refused, .. } => refused.fmt(f),
            Self::NotTyped => f.write_str("no /murmur command was typed just now"),
            Self::NoInstance => f.write_str("murmur cannot tell which Claude instance this is"),
            Self::Timeout => f.write_str("the murmur daemon did not answer in time"),
            Self::UnexpectedReply => f.write_str("the murmur daemon gave an unexpected answer"),
            Self::Arguments(_) => f.write_str("the tool's arguments are not valid"),
            Self::UnknownTool(name) => write!(f, "there is no tool named {name:?}"),
            Self::MessageId(id) => write!(f, "{id:?} is not the ID of a message here"),
            Self::Cursor(value) => write!(f, "{value:?} is not a position in the history"),
            Self::Hash(value) => write!(f, "{value:?} is not the hash of one file here"),
            Self::UnknownSkillOption(value) => write!(f, "/murmur does not understand {value:?}"),
            Self::Mcp(_) => f.write_str("the MCP connection failed"),
            Self::PluginFiles(_) => f.write_str("the plugin's files could not be written"),
            Self::ClaudeMissing(_) => f.write_str("the claude command could not be started"),
            Self::ClaudeFailed { command, .. } => write!(f, "`{command}` failed"),
        }
    }
}

impl std::error::Error for AgentError {}

impl Diagnostic for AgentError {
    fn code(&self) -> &'static str {
        match self {
            Self::Client(error) => error.code(),
            Self::Core(error) => error.code(),
            Self::Refused(refused) | Self::Form { refused, .. } => refused.code(),
            Self::NotTyped => "skill.not_typed",
            Self::NoInstance => "claude.no_instance",
            Self::Timeout => "daemon.timeout",
            Self::UnexpectedReply => "daemon.unexpected_reply",
            Self::Arguments(_) => "tool.arguments",
            Self::UnknownTool(_) => "tool.unknown",
            Self::MessageId(_) => "message.unknown",
            Self::Cursor(_) => "history.position",
            Self::Hash(_) => "file.hash",
            Self::UnknownSkillOption(_) => "skill.option",
            Self::Mcp(_) => "mcp.connection",
            Self::PluginFiles(_) => "plugin.files",
            Self::ClaudeMissing(_) => "claude.missing",
            Self::ClaudeFailed { .. } => "claude.failed",
        }
    }

    fn why(&self) -> String {
        match self {
            Self::Client(error) => error.why(),
            Self::Core(error) => error.why(),
            Self::Refused(refused) | Self::Form { refused, .. } => refused.why(),
            Self::NotTyped => {
                "murmur only runs what the Human types after /murmur, and its hook saw nothing"
                    .into()
            }
            Self::NoInstance => "CLAUDE_CODE_SESSION_ID is not set".into(),
            Self::Timeout => "it may be busy; the request may still take effect".into(),
            Self::UnexpectedReply => "the daemon may be an older or newer version".into(),
            Self::UnknownTool(_) => "it may belong to another version of murmur".into(),
            Self::MessageId(_) => {
                "message IDs look like a1b2c3-42, and the machine must be in the room".into()
            }
            Self::Cursor(_) => "positions look like 1766500000000.0".into(),
            Self::Hash(_) => "a hash is 64 hexadecimal digits, or a unique start of one".into(),
            Self::UnknownSkillOption(_) => {
                "it takes on, off or status, or a name for this instance".into()
            }
            Self::Arguments(detail)
            | Self::Mcp(detail)
            | Self::PluginFiles(detail)
            | Self::ClaudeMissing(detail)
            | Self::ClaudeFailed { detail, .. } => detail.clone(),
        }
    }

    fn fix(&self) -> String {
        match self {
            Self::Client(error) => return error.fix(),
            Self::Core(error) => return error.fix(),
            Self::Refused(refused) | Self::Form { refused, .. } => return refused.fix(),
            Self::NotTyped => {
                "type the command again; if it repeats, run `murmur plugin install` and start a new \
                 Claude session"
            }
            Self::NoInstance => "ask the Human to run /murmur in this Claude instance",
            Self::Timeout => "check the result with `murmur history` before trying again",
            Self::UnexpectedReply => "run `murmur service restart`",
            Self::Arguments(_) => "correct the arguments and call the tool again",
            Self::UnknownTool(_) => "restart Claude Code to reload murmur's tools",
            Self::MessageId(_) => "copy the id shown with the message",
            Self::Cursor(_) => "copy the `before` value shown with the history",
            Self::Hash(_) => "copy the hash shown with the attachment",
            Self::UnknownSkillOption(_) => {
                "use /murmur to enable, /murmur off to disable, or /murmur build-box to set a name"
            }
            Self::Mcp(_) => "restart Claude Code",
            Self::PluginFiles(_) => "check the permissions of murmur's data folder",
            Self::ClaudeMissing(_) => "install Claude Code, or make sure `claude` is on the PATH",
            Self::ClaudeFailed { .. } => "run the command yourself to see the full output",
        }
        .into()
    }
}
