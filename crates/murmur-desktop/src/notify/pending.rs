//! Notices kept in a folder for the status bar and for the next CLI command,
//! which run as separate processes.

use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};

use crate::{DesktopError, files, text::one_line};

/// Older ones are dropped, so a machine nobody looks at does not collect them.
const MAX_PENDING: usize = 20;
const MAX_LINE: usize = 300;
/// A status bar that has not asked for this long is not running.
const BAR_ALIVE: Duration = Duration::from_secs(90);
/// How long the status bar shows a notice.
const BAR_NOTICE: Duration = Duration::from_secs(20);

#[derive(Serialize, Deserialize)]
struct BarNotice {
    text: String,
    at: u64,
}

fn seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

pub(crate) struct Pending {
    folder: PathBuf,
}

impl Pending {
    pub fn new(folder: &Path) -> Self {
        Self {
            folder: folder.to_owned(),
        }
    }

    fn write(&self, name: &str, contents: &[u8]) -> Result<(), DesktopError> {
        fs::create_dir_all(&self.folder)
            .map_err(|error| DesktopError::file(&self.folder, &error))?;
        files::write(&self.folder.join(name), contents)
    }

    pub fn add(&self, line: &str) -> Result<(), DesktopError> {
        let mut lines = self.read_lines("notices")?;
        lines.push(one_line(line, MAX_LINE));
        let first = lines.len().saturating_sub(MAX_PENDING);
        let kept = lines.get(first..).unwrap_or_default();
        self.write("notices", (kept.join("\n") + "\n").as_bytes())
    }

    /// Takes all waiting notices, so that each is shown once.
    pub fn take(&self) -> Result<Vec<String>, DesktopError> {
        // Moved first, so that two commands cannot both show them.
        let taken = self.folder.join(format!("notices.{}", std::process::id()));
        if fs::rename(self.folder.join("notices"), &taken).is_err() {
            return Ok(Vec::new());
        }
        let lines = self.read_lines(&format!("notices.{}", std::process::id()));
        let _ = fs::remove_file(taken);
        lines
    }

    fn read_lines(&self, name: &str) -> Result<Vec<String>, DesktopError> {
        let contents = files::read(&self.folder.join(name))?.unwrap_or_default();
        Ok(String::from_utf8_lossy(&contents)
            .lines()
            .map(|line| one_line(line, MAX_LINE))
            .collect())
    }

    /// Called by the status bar each time it is drawn.
    pub fn bar_is_alive(&self) -> Result<(), DesktopError> {
        self.write("bar-seen", seconds().to_string().as_bytes())
    }

    pub fn has_bar(&self) -> bool {
        let seen = files::read(&self.folder.join("bar-seen")).ok().flatten();
        seen.and_then(|seen| String::from_utf8(seen).ok()?.trim().parse::<u64>().ok())
            .is_some_and(|seen| seconds().abs_diff(seen) < BAR_ALIVE.as_secs())
    }

    pub fn tell_bar(&self, line: &str) -> Result<(), DesktopError> {
        let notice = BarNotice {
            text: one_line(line, MAX_LINE),
            at: seconds(),
        };
        let json = serde_json::to_vec(&notice).unwrap_or_default();
        self.write("bar-notice", &json)
    }

    pub fn bar_notice(&self) -> Option<String> {
        let json = files::read(&self.folder.join("bar-notice")).ok()??;
        let notice: BarNotice = serde_json::from_slice(&json).ok()?;
        (seconds().abs_diff(notice.at) < BAR_NOTICE.as_secs())
            .then(|| one_line(&notice.text, MAX_LINE))
    }
}
