//! Installs the Claude Code plugin. Its files are part of the binary, so the
//! plugin always matches the version of murmur that it calls.

use std::{fs, path::Path, process::Command};

use crate::{AgentError, locate};

const FILES: [(&str, &str); 9] = [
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
        "murmur/hooks/drive.js",
        include_str!("../../../plugin/murmur/hooks/drive.js"),
    ),
    (
        "murmur/hooks/told.js",
        include_str!("../../../plugin/murmur/hooks/told.js"),
    ),
    (
        "murmur/skills/murmur/SKILL.md",
        include_str!("../../../plugin/murmur/skills/murmur/SKILL.md"),
    ),
    (
        "murmur/skills/messaging/SKILL.md",
        include_str!("../../../plugin/murmur/skills/messaging/SKILL.md"),
    ),
    (
        "murmur/skills/asdlc/SKILL.md",
        include_str!("../../../plugin/murmur/skills/asdlc/SKILL.md"),
    ),
];

const MARKETPLACE: &str = "murmur";
pub(crate) const PLUGIN: &str = "murmur@murmur";

/// Runs the `claude` command.
pub trait Claude {
    /// Returns what it printed, or fails if it exits with an error.
    fn run(&self, arguments: &[&str]) -> Result<String, AgentError>;
}

/// The `claude` of this machine, wherever it is.
pub struct InstalledClaude;

impl Claude for InstalledClaude {
    fn run(&self, arguments: &[&str]) -> Result<String, AgentError> {
        let program = locate::find_thoroughly().unwrap_or_else(|| "claude".into());
        let mut command = Command::new(&program);
        // Next to it is the Node that runs it, if it needs one.
        if let Some(folder) = program.parent().filter(|folder| folder.is_absolute()) {
            let path = std::env::var_os("PATH").unwrap_or_default();
            let folders = std::env::split_paths(&path).chain([folder.to_owned()]);
            if let Ok(path) = std::env::join_paths(folders) {
                command.env("PATH", path);
            }
        }
        let output = command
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

/// Writes the marketplace with the plugin into `folder`. It starts murmur by its
/// full path `program`, since Claude Code may not have its folder on the PATH.
pub fn write_plugin(folder: &Path, program: &Path) -> Result<(), AgentError> {
    let program = program.to_string_lossy();
    let quoted = serde_json::Value::from(&*program).to_string();
    // A shell reads this one.
    let is_plain = |c: char| c.is_ascii_alphanumeric() || "/._-".contains(c);
    let is_plain = program.chars().all(is_plain);
    for (name, content) in FILES {
        let mut content = content
            .replace(r#""command": "murmur""#, &format!(r#""command": {quoted}"#))
            .replace(
                "const MURMUR = 'murmur'",
                &format!("const MURMUR = {quoted}"),
            );
        if is_plain {
            content = content
                .replace("Bash(murmur skill)", &format!("Bash({program} skill)"))
                .replace("!`murmur skill`", &format!("!`{program} skill`"));
        }
        let path = folder.join(name);
        let failed =
            |error: std::io::Error| AgentError::PluginFiles(format!("{}: {error}", path.display()));
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(failed)?;
        }
        fs::write(&path, content).map_err(failed)?;
    }
    remove_old_skills(&folder.join("murmur/skills"))
}

/// Skills of other versions. Claude Code would go on offering them.
fn remove_old_skills(folder: &Path) -> Result<(), AgentError> {
    let failed =
        |error: std::io::Error| AgentError::PluginFiles(format!("{}: {error}", folder.display()));
    for entry in fs::read_dir(folder).map_err(failed)? {
        let entry = entry.map_err(failed)?;
        let start = format!("murmur/skills/{}/", entry.file_name().to_string_lossy());
        let is_folder = entry.file_type().map_err(failed)?.is_dir();
        if is_folder && !FILES.iter().any(|(name, _)| name.starts_with(&start)) {
            fs::remove_dir_all(entry.path()).map_err(failed)?;
        }
    }
    Ok(())
}

/// Installs or updates the plugin for this user. `folder` must stay in place,
/// because Claude Code reads updates from it. Repeating it is safe.
pub fn install_plugin(
    claude: &dyn Claude,
    folder: &Path,
    program: &Path,
) -> Result<(), AgentError> {
    write_plugin(folder, program)?;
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
