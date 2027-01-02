//! Checks shared by `murmur setup` and `murmur doctor`. Gathering facts and
//! judging them are separate, so every system can be tested on any other.

mod facts;
mod hotkeys;
mod install;
mod judge;
mod phones;
mod plan;

use serde::Serialize;

use crate::{
    look::{Look, State, Tone},
    text::{clean, indent, width},
};

pub use facts::{Claude, Desktop, FIREWALL, Facts, Firewall, Port, gather, shields_up};
pub use hotkeys::{Hotkeys, NOTICES, hotkeys};
pub use install::{Host, Os, Tool};
pub use judge::judge;
pub use phones::{phones, web};
pub use plan::{Fetcher, Means, Step};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    Ok,
    Warning,
    Problem,
}

/// A change murmur can make itself, always after asking.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Repair {
    AllowIncoming,
    /// Lets murmur, and nothing else, through the firewall of macOS.
    Firewall,
    EnableService,
    RestartService,
    /// Runs the steps of the last update that did not work.
    MoveOn,
    /// Adds murmur to Claude Code.
    Plugin,
    /// Sets the hotkeys up on this desktop.
    Hotkeys,
    /// Has i3 read its config again.
    ReloadI3,
    /// Installs the client, starts it, or signs it in. Each explains itself and asks.
    Tailscale,
}

impl Repair {
    /// What the Human is asked before it. `None` if it asks for itself.
    pub fn question(self) -> Option<&'static str> {
        Some(match self {
            Self::AllowIncoming => "Let other machines connect (tailscale set --shields-up=false)?",
            Self::Firewall => {
                "Let murmur, and nothing else, through this Mac's firewall? macOS asks for your \
                 password, which murmur does not see."
            }
            Self::MoveOn => "Run the steps of the last update that did not work?",
            Self::Plugin => {
                "Add murmur to Claude Code, so that a session can join with /murmur (murmur \
                 plugin install)?"
            }
            Self::Hotkeys => {
                "Set up the keys to copy and paste between machines (murmur hotkeys install)?"
            }
            Self::ReloadI3 => "Have i3 load the keys of murmur (i3-msg reload)?",
            Self::EnableService => "Start murmur now and at every login (murmur service enable)?",
            Self::RestartService => "Restart murmur (murmur service restart)?",
            Self::Tailscale => return None,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Check {
    pub name: &'static str,
    pub level: Level,
    /// murmur cannot work without it.
    pub required: bool,
    /// What was found.
    pub found: String,
    /// What does not work because of it.
    pub lost: Option<String>,
    pub fix: Option<String>,
    /// For `murmur explain`.
    pub code: Option<&'static str>,
    #[serde(skip)]
    pub repair: Option<Repair>,
}

impl Check {
    pub fn ok(name: &'static str, required: bool, found: impl Into<String>) -> Self {
        Self {
            name,
            level: Level::Ok,
            required,
            found: found.into(),
            lost: None,
            fix: None,
            code: None,
            repair: None,
        }
    }

    pub fn bad(
        name: &'static str,
        code: &'static str,
        found: impl Into<String>,
        fix: impl Into<String>,
    ) -> Self {
        Self {
            level: Level::Problem,
            code: Some(code),
            fix: Some(fix.into()),
            ..Self::ok(name, true, found)
        }
    }

    pub fn warning(
        name: &'static str,
        code: &'static str,
        found: impl Into<String>,
        lost: impl Into<String>,
        fix: impl Into<String>,
    ) -> Self {
        Self {
            level: Level::Warning,
            required: false,
            lost: Some(lost.into()),
            ..Self::bad(name, code, found, fix)
        }
    }

    pub fn repaired_by(self, repair: Repair) -> Self {
        Self {
            repair: Some(repair),
            ..self
        }
    }

    pub fn blocks(&self) -> bool {
        self.required && self.level == Level::Problem
    }
}

fn state(level: Level) -> State {
    match level {
        Level::Ok => ("✓", "ok", Tone::Good),
        Level::Warning => ("!", "warning", Tone::Warn),
        Level::Problem => ("✗", "problem", Tone::Bad),
    }
}

pub fn view(look: &Look, checks: &[Check]) -> String {
    let names = checks
        .iter()
        .map(|check| width(check.name))
        .max()
        .unwrap_or(0);
    // Narrow terminals get the explanation below the name instead of beside it.
    let beside = look.width.is_none_or(|limit| limit >= 60);
    let left = if beside { names + 13 } else { 4 };
    let mut text = String::new();
    for check in checks {
        let (symbol, word, tone) = state(check.level);
        text += &look.paint(tone, &format!("{symbol} {word:<7}"));
        text += &format!("  {}", look.paint(Tone::Strong, check.name));
        let kind = if check.required || check.level == Level::Ok {
            ""
        } else {
            " (optional)"
        };
        let found = indent(&(clean(&check.found) + kind), left, look.width);
        if beside {
            text += &" ".repeat(names - width(check.name) + 2);
            text += found.trim_start();
        } else {
            text += &format!("\n{found}");
        }
        let mut line = |label: &str, content: &str| {
            let body = indent(&clean(content), left + label.len() + 1, look.width);
            let label = look.paint(Tone::Quiet, label);
            text += &format!("{}{label} {}", " ".repeat(left), body.trim_start());
        };
        if let Some(lost) = &check.lost {
            line("lost:", lost);
        }
        if let Some(fix) = &check.fix {
            line("fix:", fix);
        }
    }
    text
}
