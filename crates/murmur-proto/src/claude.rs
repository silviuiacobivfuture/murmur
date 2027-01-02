//! What Claude Code has at an agent beside its conversation: MCP servers, plugins, rules,
//! hooks and the files that it reads at its start. In its terminal each of them is a panel.
//! murmur has screens for them, since nobody would see a panel here.
//!
//! No key is ever in what is shown. See `McpValue` for the way of a key to Claude Code.

mod change;
mod check;
mod hide;
mod kinds;
mod paste;
mod refused;
mod server;

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

pub use self::{
    change::{ClaudeChange, NEXT_START, SAVED_KEY},
    hide::{KEY_MASK, hide_keys},
    kinds::{McpState, MemoryFile, PluginState, RuleKind},
    paste::read_server,
    refused::ClaudeRefused,
    server::{MAX_SERVER_PARTS, McpDraft, McpKind, McpShown, McpValue, login_command, tools_key},
};
use crate::{DriveWay, facts, main_name};

/// The longest file that Claude Code reads at its start and that murmur changes.
pub const MAX_MEMORY: usize = 256 * 1024;
/// Of each list. More would only be a broken file.
pub const MAX_LISTED: usize = 500;

/// Why there is no button that turns hooks off.
pub const HOOKS_NOTE: &str = "murmur can only show them. Claude Code turns hooks off all \
     together, and then murmur does not work in it any more. Hooks that a plugin brings are \
     not in this list.";
/// Above the list of servers.
pub const SERVERS_NOTE: &str = "An MCP server gives an agent more tools. It is a program that \
     runs on that machine, or a service that gets what the agent sends to it.";
/// Above the list of `CLAUDE.md` files.
pub const MEMORY_NOTE: &str =
    "Claude Code reads these files at its start. They tell it how you want it to work.";
/// Above the list of skills and commands.
pub const SKILLS_NOTE: &str =
    "These are the ones that the agent has now. Choose one to put it into the chat.";
/// For a server that wants a login with a browser.
pub const LOGIN_NOTE: &str = "It wants a login in a browser. Run this in a terminal on that \
     machine, then connect it again:";

/// Where Claude Code keeps something, and so for whom it counts.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum ClaudeScope {
    /// For the Human in the folder of the agent.
    #[default]
    Folder,
    /// In a file of the project, which others get with it.
    Project,
    /// For the Human in all folders.
    All,
    /// A plugin brought it, or an organization, or an account. It can only be turned off.
    #[serde(other)]
    Other,
}

impl ClaudeScope {
    /// Those that can be chosen.
    pub const ALL: [Self; 3] = [Self::Folder, Self::Project, Self::All];

    /// The word of Claude Code.
    pub fn flag(self) -> Option<&'static str> {
        match self {
            Self::Folder => Some("local"),
            Self::Project => Some("project"),
            Self::All => Some("user"),
            Self::Other => None,
        }
    }

    pub fn from_flag(word: &str) -> Self {
        let mut all = Self::ALL.into_iter();
        all.find(|scope| scope.flag() == Some(word))
            .unwrap_or(Self::Other)
    }

    /// What is typed in a terminal.
    pub fn word(self) -> &'static str {
        match self {
            Self::Folder => "folder",
            Self::Project => "project",
            Self::All => "all",
            Self::Other => "other",
        }
    }

    pub fn from_word(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|scope| scope.word() == word)
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Folder => "This folder",
            Self::Project => "This project",
            Self::All => "All folders",
            Self::Other => "Not from you",
        }
    }

    pub fn about(self) -> &'static str {
        match self {
            Self::Folder => "For you, in the folder of this agent.",
            Self::Project => {
                "For everybody who has the project. It is in a file of the project, so a key \
                 cannot be in it."
            }
            Self::All => "For you, in all folders of that machine.",
            Self::Other => "A plugin, your account or your organization brought it.",
        }
    }
}

/// One MCP server.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct McpServer {
    pub name: String,
    #[serde(deserialize_with = "facts::readable")]
    pub scope: ClaudeScope,
    #[serde(deserialize_with = "facts::readable")]
    pub state: McpState,
    /// How it is reached, without its keys. `None` if only the Claude knows it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shown: Option<McpShown>,
    /// The names of its tools, if it is connected.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tools: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClaudePlugin {
    /// With its marketplace, such as `tools@shop`.
    pub name: String,
    #[serde(deserialize_with = "facts::readable")]
    pub scope: ClaudeScope,
    #[serde(deserialize_with = "facts::readable")]
    pub state: PluginState,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub version: String,
}

impl ClaudePlugin {
    /// Without murmur's plugin an agent is none any more, so nobody turns it off here.
    pub fn is_murmurs(&self) -> bool {
        is_murmurs(&self.name)
    }
}

pub(crate) fn is_murmurs(name: &str) -> bool {
    name.split('@').next() == Some("murmur")
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClaudeRule {
    pub kind: RuleKind,
    /// Such as `Bash(npm test:*)`.
    pub rule: String,
    #[serde(default, deserialize_with = "facts::readable")]
    pub scope: ClaudeScope,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClaudeHook {
    /// Such as `PreToolUse`.
    pub event: String,
    /// For which tools. Empty: for all.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub matcher: String,
    /// What it runs, without keys.
    pub runs: String,
    #[serde(deserialize_with = "facts::readable")]
    pub scope: ClaudeScope,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemoryInfo {
    pub file: MemoryFile,
    pub path: String,
    /// `None` if there is no such file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bytes: Option<u64>,
}

/// What a Claude itself says about its parts, by murmur's module in it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LiveParts {
    pub version: String,
    /// Such as `default` or `plan`.
    pub mode: String,
    pub servers: Vec<LivePart>,
    pub plugins: Vec<LivePart>,
    /// The names of tools by server, as they are in the full name of each tool.
    pub tools: BTreeMap<String, Vec<String>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LivePart {
    pub name: String,
    pub scope: String,
    pub state: String,
}

/// All of it for one agent, `DriveReply::Parts`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClaudeParts {
    /// The mark of its conversation, as in `AgentState`.
    pub conversation: String,
    pub folder: String,
    pub way: DriveWay,
    /// Of its Claude Code. Empty if it is not known.
    pub version: String,
    pub mode: String,
    /// The Claude said it just now. Without it only what its files say is here.
    pub is_live: bool,
    pub servers: Vec<McpServer>,
    pub plugins: Vec<ClaudePlugin>,
    /// Where plugins come from, by name.
    pub markets: BTreeMap<String, String>,
    pub rules: Vec<ClaudeRule>,
    pub hooks: Vec<ClaudeHook>,
    pub memory: Vec<MemoryInfo>,
    /// Files of Claude Code that murmur cannot read. What they say is missing here.
    pub unread: Vec<String>,
}

/// A screen of murmur in place of a panel of Claude Code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClaudeScreen {
    Context,
    Usage,
    Servers,
    Plugins,
    Rules,
    Hooks,
    Memory,
    Skills,
    Status,
}

impl ClaudeScreen {
    pub const ALL: [Self; 9] = [
        Self::Context,
        Self::Usage,
        Self::Servers,
        Self::Plugins,
        Self::Rules,
        Self::Hooks,
        Self::Memory,
        Self::Skills,
        Self::Status,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::Context => "New conversation",
            Self::Usage => "Usage",
            Self::Servers => "MCP servers",
            Self::Plugins => "Plugins",
            Self::Rules => "Rules for tools",
            Self::Hooks => "Hooks",
            Self::Memory => "CLAUDE.md",
            Self::Skills => "Skills",
            Self::Status => "Status",
        }
    }

    /// Which one stands for a command of Claude Code without words.
    pub fn of_command(name: &str) -> Option<Self> {
        Some(match main_name(name) {
            "clear" => Self::Context,
            "usage" | "cost" => Self::Usage,
            "mcp" => Self::Servers,
            "plugin" => Self::Plugins,
            "permissions" => Self::Rules,
            "hooks" => Self::Hooks,
            "memory" => Self::Memory,
            "skills" | "help" => Self::Skills,
            "status" => Self::Status,
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_of_a_later_claude_code_are_not_known_here() {
        let server: McpServer =
            serde_json::from_str(r#"{"name":"db","scope":"cloud","state":"sleeps"}"#)
                .unwrap_or_default();
        assert_eq!(server.name, "db");
        assert_eq!(server.scope, ClaudeScope::Other);
        assert_eq!(server.state, McpState::Unknown);
    }

    #[test]
    fn the_scopes_are_those_of_claude_code() {
        for scope in ClaudeScope::ALL {
            assert_eq!(scope.flag().map(ClaudeScope::from_flag), Some(scope));
            assert_eq!(ClaudeScope::from_word(scope.word()), Some(scope));
        }
        assert_eq!(ClaudeScope::from_flag("managed"), ClaudeScope::Other);
    }

    #[test]
    fn each_state_that_is_not_well_says_what_to_do() {
        for state in [
            McpState::Failed,
            McpState::NeedsAuth,
            McpState::Disabled,
            McpState::Unapproved,
            McpState::Unknown,
        ] {
            assert!(!state.help().is_empty(), "{state:?}");
        }
    }
}
