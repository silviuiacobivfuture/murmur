//! What the Human changes in the parts of Claude Code.

use serde::{Deserialize, Serialize};

use super::{ClaudeScope, McpDraft, MemoryFile, RuleKind};
use crate::{Secret, room::is_false};

/// Most of it counts only for a Claude that starts after it.
pub const NEXT_START: &str = "It counts from the next start of the agent.";
/// Said before a key is saved.
pub const SAVED_KEY: &str = "Claude Code keeps the key in its own settings on that machine, and \
     can read it there. murmur does not keep it, and never shows it.";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClaudeChange {
    PutServer {
        name: String,
        scope: ClaudeScope,
        server: Box<McpDraft>,
        /// One with this name is there, and this takes its place.
        #[serde(default, skip_serializing_if = "is_false")]
        replaces: bool,
    },
    RemoveServer {
        name: String,
        scope: ClaudeScope,
    },
    TurnServer {
        name: String,
        on: bool,
    },
    /// It is tried again with this.
    ReconnectServer {
        name: String,
    },
    InstallPlugin {
        plugin: String,
        scope: ClaudeScope,
    },
    TurnPlugin {
        plugin: String,
        scope: ClaudeScope,
        on: bool,
    },
    RemovePlugin {
        plugin: String,
        scope: ClaudeScope,
    },
    AddMarket {
        source: String,
    },
    RemoveMarket {
        name: String,
    },
    AddRule {
        kind: RuleKind,
        rule: String,
        scope: ClaudeScope,
    },
    RemoveRule {
        kind: RuleKind,
        rule: String,
        scope: ClaudeScope,
    },
    PutMemory {
        file: MemoryFile,
        /// It can hold anything, so it is in no log.
        text: Secret,
        /// The mark of what was read, or nothing for a new file.
        #[serde(default)]
        over: Option<String>,
    },
}

impl ClaudeChange {
    /// Something new can run, or runs without a question. So the PIN is not enough.
    pub fn needs_password(&self) -> bool {
        match self {
            Self::PutServer { .. }
            | Self::InstallPlugin { .. }
            | Self::AddMarket { .. }
            | Self::PutMemory { .. } => true,
            Self::AddRule { kind, .. } => *kind == RuleKind::Allow,
            Self::RemoveRule { kind, .. } => *kind != RuleKind::Allow,
            Self::TurnPlugin { on, .. } => *on,
            Self::RemoveServer { .. }
            | Self::TurnServer { .. }
            | Self::ReconnectServer { .. }
            | Self::RemovePlugin { .. }
            | Self::RemoveMarket { .. } => false,
        }
    }

    /// It goes through the Claude of the agent, so that one must be there.
    pub fn is_live(&self) -> bool {
        matches!(self, Self::TurnServer { .. } | Self::ReconnectServer { .. })
    }

    /// Whether a running Claude has to start again for it.
    pub fn waits_for_start(&self) -> bool {
        !self.is_live()
            && !matches!(
                self,
                Self::AddRule { .. }
                    | Self::RemoveRule { .. }
                    | Self::AddMarket { .. }
                    | Self::RemoveMarket { .. }
            )
    }

    /// Done, in one sentence.
    pub fn done(&self) -> String {
        match self {
            Self::PutServer { name, .. } => format!("The server {name} is saved."),
            Self::RemoveServer { name, .. } => format!("The server {name} is removed."),
            Self::TurnServer { name, on: true } => format!("The server {name} is on."),
            Self::TurnServer { name, .. } => format!("The server {name} is off."),
            Self::ReconnectServer { name } => format!("The server {name} connects again."),
            Self::InstallPlugin { plugin, .. } => format!("The plugin {plugin} is installed."),
            Self::TurnPlugin {
                plugin, on: true, ..
            } => format!("The plugin {plugin} is on."),
            Self::TurnPlugin { plugin, .. } => format!("The plugin {plugin} is off."),
            Self::RemovePlugin { plugin, .. } => format!("The plugin {plugin} is removed."),
            Self::AddMarket { .. } => "The marketplace is added.".into(),
            Self::RemoveMarket { name } => format!("The marketplace {name} is removed."),
            Self::AddRule { .. } => "The rule is added.".into(),
            Self::RemoveRule { .. } => "The rule is removed.".into(),
            Self::PutMemory { file, .. } => format!("{} is saved.", file.title()),
        }
    }

    /// What to read before the yes, one line each. Without any key.
    pub fn effects(&self) -> Vec<String> {
        let mut lines = match self {
            Self::PutServer { scope, server, .. } => {
                let shown = server.shown();
                let mut lines = vec![match shown.url.is_empty() {
                    true => format!("This program runs on that machine: {}", shown.line()),
                    false => format!("This service gets what the agent sends: {}", shown.line()),
                }];
                let names = [&shown.env[..], &shown.headers[..]].concat();
                if !names.is_empty() {
                    lines.push(format!("It gets values for: {}.", names.join(", ")));
                    lines.push(SAVED_KEY.into());
                }
                lines.push(scope.about().into());
                lines
            }
            Self::InstallPlugin { plugin, scope } => vec![
                format!("{plugin} can bring programs, hooks and servers that run on that machine."),
                scope.about().into(),
            ],
            Self::TurnPlugin { plugin, on, .. } => vec![match on {
                true => format!("What {plugin} brings runs again."),
                false => format!("Nothing of {plugin} runs any more. It stays installed."),
            }],
            Self::RemoveServer { name, .. } => {
                vec![format!("{name} and its keys go out of Claude Code.")]
            }
            Self::RemovePlugin { plugin, .. } => {
                vec![format!("{plugin} and what it saved are deleted there.")]
            }
            Self::AddMarket { source } => {
                vec![format!(
                    "Claude Code loads a list of plugins from {source}."
                )]
            }
            Self::RemoveMarket { name } => {
                vec![format!("The plugins from {name} are removed too.")]
            }
            Self::AddRule { kind, rule, scope } => {
                vec![format!("{rule}: {}.", kind.title()), scope.about().into()]
            }
            Self::RemoveRule { rule, .. } => vec![format!("{rule} has no rule here any more.")],
            Self::PutMemory { file, .. } => vec![file.about().into()],
            Self::TurnServer { .. } | Self::ReconnectServer { .. } => Vec::new(),
        };
        if self.waits_for_start() {
            lines.push(NEXT_START.into());
        }
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: ClaudeScope = ClaudeScope::All;

    fn rule(kind: RuleKind, rule: &str) -> ClaudeChange {
        let rule = rule.to_owned();
        ClaudeChange::AddRule {
            kind,
            rule,
            scope: ALL,
        }
    }

    #[test]
    fn what_lets_something_new_run_needs_the_password() {
        let plugin = || "tools@shop".to_owned();
        let turn = |on| ClaudeChange::TurnPlugin {
            plugin: plugin(),
            scope: ALL,
            on,
        };
        for (change, is_needed) in [
            (rule(RuleKind::Allow, "Bash"), true),
            (rule(RuleKind::Deny, "Bash"), false),
            (
                ClaudeChange::RemoveRule {
                    kind: RuleKind::Deny,
                    rule: "Bash".into(),
                    scope: ALL,
                },
                true,
            ),
            (turn(true), true),
            (turn(false), false),
            (
                ClaudeChange::InstallPlugin {
                    plugin: plugin(),
                    scope: ALL,
                },
                true,
            ),
        ] {
            assert_eq!(change.needs_password(), is_needed, "{change:?}");
        }
    }

    #[test]
    fn a_text_is_in_no_log() {
        let change = ClaudeChange::PutMemory {
            file: MemoryFile::Local,
            text: Secret("the word is blue".into()),
            over: None,
        };
        assert!(!format!("{change:?}").contains("blue"));
    }
}
