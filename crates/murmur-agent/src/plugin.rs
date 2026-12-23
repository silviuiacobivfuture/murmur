//! Installs the Claude Code plugin. Its files are part of the binary, so the
//! plugin always matches the version of murmur that it calls.

use std::{fs, path::Path, process::Command};

use crate::AgentError;

const FILES: [(&str, &str); 6] = [
    (
        ".claude-plugin/marketplace.json",
        include_str!("../../../plugin/.claude-plugin/marketplace.json"),
    ),
    (
        "murmur/.claude-plugin/plugin.json",
        include_str!("../../../plugin/murmur/.claude-plugin/plugin.json"),
    ),
    (
        "murmur/.mcp.json",
        include_str!("../../../plugin/murmur/.mcp.json"),
    ),
    (
        "murmur/hooks/hooks.json",
        include_str!("../../../plugin/murmur/hooks/hooks.json"),
    ),
    (
        "murmur/skills/murmur/SKILL.md",
        include_str!("../../../plugin/murmur/skills/murmur/SKILL.md"),
    ),
    (
        "murmur/skills/messaging/SKILL.md",
        include_str!("../../../plugin/murmur/skills/messaging/SKILL.md"),
    ),
];

const MARKETPLACE: &str = "murmur";
const PLUGIN: &str = "murmur@murmur";

/// Runs the `claude` command.
pub trait Claude {
    /// Returns what it printed, or fails if it exits with an error.
    fn run(&self, arguments: &[&str]) -> Result<String, AgentError>;
}

/// The `claude` found on the PATH.
pub struct InstalledClaude;

impl Claude for InstalledClaude {
    fn run(&self, arguments: &[&str]) -> Result<String, AgentError> {
        let output = Command::new("claude")
            .args(arguments)
            .stdin(std::process::Stdio::null())
            .output()
            .map_err(|error| AgentError::ClaudeMissing(error.to_string()))?;
        let stdout = String::from_utf8_lossy(&output.stdout);
        if output.status.success() {
            return Ok(stdout.into_owned());
        }
        let stderr = String::from_utf8_lossy(&output.stderr);
        let detail = [stderr.trim(), stdout.trim()]
            .into_iter()
            .find(|text| !text.is_empty())
            .unwrap_or("it gave no reason");
        Err(AgentError::ClaudeFailed {
            command: format!("claude {}", arguments.join(" ")),
            detail: crate::text::line(detail, 500),
        })
    }
}

/// Writes the marketplace with the plugin into `folder`.
pub fn write_plugin(folder: &Path) -> Result<(), AgentError> {
    for (name, content) in FILES {
        let path = folder.join(name);
        let failed =
            |error: std::io::Error| AgentError::PluginFiles(format!("{}: {error}", path.display()));
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(failed)?;
        }
        fs::write(&path, content).map_err(failed)?;
    }
    Ok(())
}

/// Installs or updates the plugin for this user. `folder` must stay in place,
/// because Claude Code reads updates from it. Repeating it is safe.
pub fn install_plugin(claude: &dyn Claude, folder: &Path) -> Result<(), AgentError> {
    write_plugin(folder)?;
    let source = folder.to_string_lossy();
    claude.run(&["plugin", "marketplace", "add", &source])?;
    // Needed when it was added before: `add` then keeps the old catalogue.
    claude.run(&["plugin", "marketplace", "update", MARKETPLACE])?;
    claude.run(&["plugin", "install", PLUGIN])?;
    claude.run(&["plugin", "update", PLUGIN])?;
    Ok(())
}

pub fn uninstall_plugin(claude: &dyn Claude) -> Result<(), AgentError> {
    claude.run(&["plugin", "uninstall", PLUGIN])?;
    claude.run(&["plugin", "marketplace", "remove", MARKETPLACE])?;
    Ok(())
}
