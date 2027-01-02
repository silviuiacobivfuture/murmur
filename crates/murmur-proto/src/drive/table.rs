//! Which commands of Claude Code can run from murmur. In a terminal many of them open a
//! panel or ask something, which nobody would see here, so each of those says what to do
//! in place of it.

use serde::{Deserialize, Serialize};

use crate::{ClaudeScreen, facts};

/// A command that an agent has, and what can be done with it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentCommand {
    /// Without the slash.
    pub name: String,
    pub about: String,
    pub source: CommandSource,
    pub usable: Usable,
    /// murmur has a screen that does the same. Without words it opens.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "facts::readable"
    )]
    pub screen: Option<ClaudeScreen>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommandSource {
    /// Of Claude Code.
    BuiltIn,
    Plugin,
    /// A skill or a command that somebody wrote.
    #[default]
    Own,
    /// A prompt of an MCP server.
    Mcp,
}

impl CommandSource {
    /// As Claude Code says it.
    pub fn from_word(word: &str) -> Self {
        match word {
            "builtin" => Self::BuiltIn,
            "plugin" => Self::Plugin,
            "mcp" => Self::Mcp,
            _ => Self::Own,
        }
    }

    pub fn words(self) -> &'static str {
        match self {
            Self::BuiltIn => "Claude Code",
            Self::Plugin => "plugin",
            Self::Own => "skill or own command",
            Self::Mcp => "MCP server",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Usable {
    Runs,
    /// Only with words after it, such as a name.
    WithWords {
        why: String,
    },
    /// murmur sets this itself. Without words, screens open their own choice.
    Chooser,
    Blocked {
        why: String,
        instead: String,
    },
}

impl Usable {
    pub fn is_blocked(&self) -> bool {
        matches!(self, Self::Blocked { .. })
    }
}

const PANEL: &str = "It opens a panel in the terminal, which murmur cannot show.";
const TERMINAL: &str = "It changes only the terminal of the agent.";
const ACCOUNT: &str = "It is about your account, and asks for a yes in the terminal or a browser.";
const LEAVES: &str = "It begins another conversation. The agent of this one would leave the room.";
/// For those of older versions.
const GONE: &str = "Claude Code does not have it any more.";
const ENDS: &str = "It ends this Claude, or moves it somewhere else.";

/// They run, or start work of the agent.
pub(super) const RUNS: [&str; 58] = [
    "advisor",
    "agents",
    "artifact-capabilities",
    "artifact-diagramming",
    "autofix-pr",
    "autocompact",
    "batch",
    "big-bets",
    "changelog",
    "claude-api",
    "claude-approvals",
    "claude-in-chrome",
    "code-review",
    "compact",
    "context",
    "cost",
    "dataviz",
    "debug",
    "deep-research",
    "design",
    "design-sync",
    "doctor",
    "eval-builder",
    "fast",
    "fewer-permission-prompts",
    "fork",
    "goal",
    "heapdump",
    "init",
    "insights",
    "list-agents",
    "loop",
    "motion",
    "output-style",
    "peers",
    "plan",
    "plugin-authoring",
    "recap",
    "release-notes",
    "reload-plugins",
    "reload-skills",
    "review",
    "run",
    "run-skill-generator",
    "schedule",
    "security-review",
    "ship",
    "simplify",
    "skill-doctor",
    "slides",
    "stats",
    "steward",
    "team-onboarding",
    "update-config",
    "usage",
    "verify",
    "whiteboard",
    "workflow-authoring",
];

/// Without words each of them asks for some, or opens a panel.
pub(super) const WITH_WORDS: [(&str, &str); 11] = [
    ("add-dir", "Add the path of a folder."),
    ("btw", "Add your question."),
    ("cd", "Add the path of a folder."),
    ("config", "Add what to set, such as verbose=true."),
    ("export", "Add the name of a file."),
    (
        "mcp",
        "See \"MCP servers\", or add what to do, such as: reconnect all.",
    ),
    (
        "plugin",
        "See \"Plugins\", or add what to do, such as: list.",
    ),
    ("project", "Add the ID of a project, or clear."),
    ("rename", "Add the new name."),
    ("subtask", "Add the task."),
    ("tags", "Add your tags, such as team=shop, or clear."),
];

/// Why not, and what to do in place of it.
pub(super) const BLOCKED: [(&str, &str, &str); 70] = [
    ("access", PANEL, TERMINAL_ONLY),
    (
        "android",
        PANEL,
        "Pair your phone with murmur in the settings.",
    ),
    (
        "app",
        ENDS,
        "Stop the agent in murmur first. Then open it there.",
    ),
    ("artifacts", PANEL, "Ask the agent to list them."),
    ("auto-mode-setup", PANEL, TERMINAL_ONLY),
    (
        "background",
        ENDS,
        "Start the agent without a window in murmur.",
    ),
    (
        "bashes",
        PANEL,
        "See the subagents below the agent in murmur.",
    ),
    (
        "branch",
        LEAVES,
        "Use /fork. The copy gets a conversation of its own.",
    ),
    ("buddy", TERMINAL, TERMINAL_ONLY),
    ("bug", ACCOUNT, TERMINAL_ONLY),
    (
        "checkpoint",
        PANEL,
        "Ask the agent to undo its last change.",
    ),
    ("chrome", PANEL, TERMINAL_ONLY),
    (
        "clear",
        LEAVES,
        "Use \"New conversation\" in the context of the agent. It stays in the room there.",
    ),
    ("color", TERMINAL, TERMINAL_ONLY),
    ("copy", TERMINAL, "Copy the answer from this chat."),
    (
        "desktop",
        ENDS,
        "Stop the agent in murmur first. Then open it there.",
    ),
    ("diff", PANEL, "Ask the agent to show what it changed."),
    ("exit", ENDS, "Use Stop in the menu of the agent."),
    ("feedback", ACCOUNT, TERMINAL_ONLY),
    ("focus", TERMINAL, TERMINAL_ONLY),
    ("help", PANEL, "This list has all commands of the agent."),
    (
        "hooks",
        PANEL,
        "See \"Hooks\" in the settings of the agent.",
    ),
    ("ide", PANEL, TERMINAL_ONLY),
    ("import", PANEL, TERMINAL_ONLY),
    ("install-github-app", ACCOUNT, TERMINAL_ONLY),
    ("install-slack-app", ACCOUNT, TERMINAL_ONLY),
    ("ios", PANEL, "Pair your phone with murmur in the settings."),
    ("keybindings", TERMINAL, TERMINAL_ONLY),
    ("login", ACCOUNT, TERMINAL_ONLY),
    ("logout", ACCOUNT, TERMINAL_ONLY),
    (
        "memory",
        PANEL,
        "See \"CLAUDE.md\" in the settings of the agent.",
    ),
    (
        "mobile",
        PANEL,
        "Pair your phone with murmur in the settings.",
    ),
    ("notifications", PANEL, TERMINAL_ONLY),
    ("passes", ACCOUNT, TERMINAL_ONLY),
    (
        "permissions",
        PANEL,
        "See \"Rules for tools\" in the settings of the agent.",
    ),
    ("powerup", PANEL, TERMINAL_ONLY),
    ("pr-comments", GONE, "Ask the agent to show the comments."),
    ("privacy-settings", ACCOUNT, TERMINAL_ONLY),
    ("quit", ENDS, "Use Stop in the menu of the agent."),
    ("radio", TERMINAL, TERMINAL_ONLY),
    ("rate-limit-options", ACCOUNT, TERMINAL_ONLY),
    (
        "remote-control",
        ACCOUNT,
        "You have this agent in murmur already.",
    ),
    ("remote-env", PANEL, TERMINAL_ONLY),
    ("restart", ENDS, "Use Restart in the menu of the agent."),
    (
        "resume",
        PANEL,
        "Open another conversation with `murmur agents resume`.",
    ),
    ("rewind", PANEL, "Ask the agent to undo its last change."),
    ("sandbox", PANEL, TERMINAL_ONLY),
    ("scroll-speed", TERMINAL, TERMINAL_ONLY),
    ("setup-bedrock", ACCOUNT, TERMINAL_ONLY),
    ("setup-vertex", ACCOUNT, TERMINAL_ONLY),
    ("skills", PANEL, "This list has the skills of the agent."),
    (
        "status",
        PANEL,
        "See \"Claude Code\" in the settings of the agent.",
    ),
    ("statusline", TERMINAL, TERMINAL_ONLY),
    ("stickers", ACCOUNT, TERMINAL_ONLY),
    ("stop", ENDS, "Use Stop in the menu of the agent."),
    (
        "tasks",
        PANEL,
        "See the subagents below the agent in murmur.",
    ),
    ("teleport", PANEL, TERMINAL_ONLY),
    ("terminal-setup", TERMINAL, TERMINAL_ONLY),
    ("theme", TERMINAL, TERMINAL_ONLY),
    ("tp", PANEL, TERMINAL_ONLY),
    ("tui", TERMINAL, TERMINAL_ONLY),
    ("ultraplan", GONE, "Use /plan."),
    (
        "ultrareview",
        ACCOUNT,
        "Use /code-review, or type it in the terminal of the agent.",
    ),
    ("undo", PANEL, "Ask the agent to undo its last change."),
    ("upgrade", ACCOUNT, TERMINAL_ONLY),
    ("usage-credits", ACCOUNT, TERMINAL_ONLY),
    ("vim", GONE, "Use /config in the terminal of the agent."),
    ("voice", TERMINAL, TERMINAL_ONLY),
    ("web-setup", ACCOUNT, TERMINAL_ONLY),
    ("workflows", PANEL, TERMINAL_ONLY),
];

const TERMINAL_ONLY: &str = "Type it in the terminal of the agent.";

/// What can be done with a command.
pub fn usable(name: &str, source: CommandSource) -> Usable {
    if source != CommandSource::BuiltIn {
        return Usable::Runs;
    }
    if matches!(name, "model" | "effort") {
        return Usable::Chooser;
    }
    if RUNS.contains(&name) {
        return Usable::Runs;
    }
    if let Some((_, why)) = WITH_WORDS.iter().find(|(known, _)| *known == name) {
        return Usable::WithWords {
            why: (*why).to_owned(),
        };
    }
    let known = BLOCKED.iter().find(|(known, ..)| *known == name);
    let (why, instead) = known.map_or(
        (
            "This version of murmur does not know this command. It may ask something in the \
             terminal.",
            TERMINAL_ONLY,
        ),
        |(_, why, instead)| (*why, *instead),
    );
    Usable::Blocked {
        why: why.to_owned(),
        instead: instead.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_command_stands_once() {
        let words = WITH_WORDS.iter().map(|(name, _)| *name);
        let blocked = BLOCKED.iter().map(|(name, ..)| *name);
        let mut all: Vec<_> = RUNS.into_iter().chain(words).chain(blocked).collect();
        let count = all.len();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), count);
    }

    #[test]
    fn what_ends_or_asks_never_runs_and_what_is_new_neither() {
        for name in [
            "exit",
            "logout",
            "login",
            "resume",
            "restart",
            "from-tomorrow",
        ] {
            assert!(usable(name, CommandSource::BuiltIn).is_blocked(), "{name}");
        }
        // A skill of somebody can have such a name.
        assert_eq!(usable("exit", CommandSource::Own), Usable::Runs);
        assert_eq!(usable("model", CommandSource::BuiltIn), Usable::Chooser);
    }
}
