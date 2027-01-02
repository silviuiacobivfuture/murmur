//! How the parts of Claude Code stand, in words.

use serde::{Deserialize, Serialize};

/// How the connection of a server stands, as the Claude of the agent says it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum McpState {
    Connected,
    Pending,
    Failed,
    NeedsAuth,
    Disabled,
    /// It is in a file of the project, and nobody said yes to it.
    Unapproved,
    /// The agent is closed, or began before the server was added.
    #[default]
    #[serde(other)]
    Unknown,
}

impl McpState {
    pub fn title(self) -> &'static str {
        match self {
            Self::Connected => "Connected",
            Self::Pending => "It connects",
            Self::Failed => "Not connected",
            Self::NeedsAuth => "It needs a login",
            Self::Disabled => "Off",
            Self::Unapproved => "It waits for a yes",
            Self::Unknown => "Not known",
        }
    }

    /// Why, and what to do. Empty if all is well.
    pub fn help(self) -> &'static str {
        match self {
            Self::Connected | Self::Pending => "",
            Self::Failed => {
                "It did not start, or it did not answer. Look at its command, its address and its \
                 key. Then connect it again."
            }
            Self::NeedsAuth => "Change its key, or log in with a browser on that machine.",
            Self::Disabled => "Turn it on to use it.",
            Self::Unapproved => {
                "It came with the project. Claude Code asks about it in the terminal of the agent, \
                 at the next start."
            }
            Self::Unknown => "It counts from the next start of the agent.",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PluginState {
    Enabled,
    Disabled,
    Failed,
    #[default]
    #[serde(other)]
    Unknown,
}

impl PluginState {
    pub fn title(self) -> &'static str {
        match self {
            Self::Enabled => "On",
            Self::Disabled => "Off",
            Self::Failed => "On, but with an error",
            Self::Unknown => "Not known",
        }
    }
}

/// What Claude Code does when a tool fits a rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuleKind {
    Allow,
    Ask,
    Deny,
}

impl RuleKind {
    pub const ALL: [Self; 3] = [Self::Allow, Self::Ask, Self::Deny];

    pub fn word(self) -> &'static str {
        match self {
            Self::Allow => "allow",
            Self::Ask => "ask",
            Self::Deny => "deny",
        }
    }

    pub fn from_word(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.word() == word)
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Allow => "Runs without a question",
            Self::Ask => "Always asks",
            Self::Deny => "Never runs",
        }
    }
}

/// A file with instructions that Claude Code reads at its start.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MemoryFile {
    /// In the settings of Claude Code, for all folders.
    All,
    /// `CLAUDE.md` in the folder of the agent.
    Project,
    /// `.claude/CLAUDE.md` in that folder.
    Inside,
    /// `CLAUDE.local.md` in that folder.
    Local,
}

impl MemoryFile {
    pub const ALL: [Self; 4] = [Self::All, Self::Project, Self::Inside, Self::Local];

    /// What is typed in a terminal.
    pub fn word(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Project => "project",
            Self::Inside => "inside",
            Self::Local => "local",
        }
    }

    pub fn from_word(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|file| file.word() == word)
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::All => "CLAUDE.md for all folders",
            Self::Project => "CLAUDE.md of this folder",
            Self::Inside => ".claude/CLAUDE.md of this folder",
            Self::Local => "CLAUDE.local.md of this folder",
        }
    }

    pub fn about(self) -> &'static str {
        match self {
            Self::All => "Each Claude of yours on that machine reads it.",
            Self::Project | Self::Inside => "Everybody who has the project can read it.",
            Self::Local => "Only for you, in this folder.",
        }
    }
}
