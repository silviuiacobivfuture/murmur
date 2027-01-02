//! The editor of the Human, for texts of more than a line.

use std::{env, io::Write, path::Path, process::Command};

use tempfile::NamedTempFile;

use crate::{CliError, Env};

/// As `$VISUAL` and `$EDITOR` name it, perhaps with arguments.
pub fn program() -> String {
    let set = |name| env::var(name).ok().filter(|name| !name.trim().is_empty());
    let usual = if cfg!(windows) { "notepad" } else { "vi" };
    set("VISUAL")
        .or_else(|| set("EDITOR"))
        .unwrap_or(usual.into())
}

/// A text that somebody worked on. It goes away with this, unless it is kept.
pub struct Draft(NamedTempFile);

impl Draft {
    /// Opens the editor, and waits until it is closed.
    pub fn write(env: &mut Env, start: &str) -> Result<Self, CliError> {
        if !env.can_ask() {
            return Err(CliError::NeedsInput {
                what: "an editor",
                flag: "`murmur context set WHAT --file PATH`",
            });
        }
        let failed = |error: std::io::Error| CliError::Input(error.to_string());
        // Only the Human can read it.
        let named = tempfile::Builder::new()
            .prefix("murmur-")
            .suffix(".md")
            .tempfile();
        let mut file = named.map_err(failed)?;
        file.write_all(start.as_bytes()).map_err(failed)?;
        file.flush().map_err(failed)?;
        env.talk.rest();
        let mut words = env.editor.split_whitespace();
        let program = words.next().unwrap_or("vi");
        let ran = Command::new(program).args(words).arg(file.path()).status();
        let draft = Self(file);
        match ran {
            Ok(status) if status.success() => Ok(draft),
            Ok(_) => Err(draft.lost(env, CliError::Declined)),
            Err(error) => Err(CliError::Input(format!(
                "the editor {program} did not start: {error}"
            ))),
        }
    }

    pub fn text(&self) -> Result<String, CliError> {
        read(self.0.path())
    }

    /// Also the empty lines at its ends.
    pub fn whole(&self) -> Result<String, CliError> {
        whole(self.0.path())
    }

    /// Keeps the file, since `error` stopped what was to happen with it.
    pub fn lost(self, env: &mut Env, error: CliError) -> CliError {
        if let Ok((_, path)) = self.0.keep() {
            env.note(&format!("Your text is still in {}.", path.display()));
        }
        error
    }
}

pub fn read(path: &Path) -> Result<String, CliError> {
    Ok(whole(path)?.trim().to_owned())
}

/// As `read`, with the empty lines at its ends.
pub fn whole(path: &Path) -> Result<String, CliError> {
    let text = std::fs::read_to_string(path);
    text.map_err(|error| CliError::Input(format!("{}: {error}", path.display())))
}
