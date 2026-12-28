//! The notes that hooks leave about running Claude processes, and whether those
//! still run. The daemon reads them, because a Claude that is killed says nothing.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Which session a Claude process is in. Kept under its process ID.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Note {
    pub claude_session: String,
    pub title: Option<String>,
    /// Tells the process from a later one with the same ID, see `started`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started: Option<String>,
}

/// Next to the daemon's socket, in a folder only this user can open. Windows
/// pipes have no folder, and there an MCP server cannot learn its parent.
pub fn folder(socket: &Path) -> Option<PathBuf> {
    if cfg!(windows) {
        return None;
    }
    Some(socket.parent()?.join("instances"))
}

/// Every note, with the process it is about.
pub fn notes(socket: &Path) -> Vec<(u32, Note)> {
    let files = folder(socket).and_then(|folder| std::fs::read_dir(folder).ok());
    let files = files.into_iter().flatten().flatten();
    let read = |file: std::fs::DirEntry| {
        let path = file.path();
        if path.extension()? != "json" {
            return None;
        }
        let pid = path.file_stem()?.to_str()?.parse().ok()?;
        Some((
            pid,
            serde_json::from_slice(&std::fs::read(path).ok()?).ok()?,
        ))
    };
    files.filter_map(read).collect()
}

/// When a process began, in a form that only serves to compare. `None` if it
/// ended, or if that cannot be told here.
pub fn started(pid: u32) -> Option<String> {
    match look(pid) {
        Found::Running(started) => Some(started),
        Found::Ended | Found::Unknown => None,
    }
}

/// Whether the process that began at `started` still runs. `None` if that cannot
/// be told: then nobody may take it for ended.
pub fn is_running(pid: u32, started: &str) -> Option<bool> {
    // Inside a container the same number means another process.
    let place = |text: &str| text.split_once(' ').map(|(place, _)| place.to_owned());
    if place(started)? != own_place()? {
        return None;
    }
    match look(pid) {
        Found::Running(now) => Some(now == started),
        Found::Ended => Some(false),
        Found::Unknown => None,
    }
}

#[cfg_attr(not(unix), expect(dead_code, reason = "nothing can be told there yet"))]
enum Found {
    Running(String),
    Ended,
    Unknown,
}

#[cfg(target_os = "linux")]
fn own_place() -> Option<String> {
    let place = std::fs::read_link("/proc/self/ns/pid").ok()?;
    Some(place.to_string_lossy().into_owned())
}

#[cfg(target_os = "linux")]
fn look(pid: u32) -> Found {
    let Some(place) = own_place() else {
        return Found::Unknown;
    };
    let stat = match std::fs::read_to_string(format!("/proc/{pid}/stat")) {
        Ok(stat) => stat,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Found::Ended,
        Err(_) => return Found::Unknown,
    };
    // The name before it can contain anything, also brackets and spaces.
    let fields = stat
        .rsplit_once(')')
        .map(|(_, rest)| rest.split_whitespace());
    let Some(mut fields) = fields else {
        return Found::Unknown;
    };
    match (fields.next(), fields.nth(18)) {
        // It ended, and its parent did not look yet.
        (Some("Z" | "X"), _) => Found::Ended,
        (Some(_), Some(ticks)) => Found::Running(format!("{place} {ticks}")),
        _ => Found::Unknown,
    }
}

#[cfg(all(unix, not(target_os = "linux")))]
fn own_place() -> Option<String> {
    Some("ps".into())
}

#[cfg(all(unix, not(target_os = "linux")))]
fn look(pid: u32) -> Found {
    ask_ps(pid)
}

/// For systems without `/proc`. Tested on all.
#[cfg(all(unix, any(test, not(target_os = "linux"))))]
fn ask_ps(pid: u32) -> Found {
    let mut ps = std::process::Command::new("ps");
    // The time must look the same for the hook and for the daemon.
    ps.env("LC_ALL", "C").env("TZ", "UTC");
    ps.args(["-o", "stat=,lstart=", "-p", &pid.to_string()]);
    let Ok(output) = ps.output() else {
        return Found::Unknown;
    };
    let text = String::from_utf8_lossy(&output.stdout);
    let mut words = text.split_whitespace();
    match words.next() {
        Some(state) if state.starts_with('Z') => Found::Ended,
        Some(_) => Found::Running(format!("ps {}", words.collect::<Vec<_>>().join(" "))),
        // It says nothing about one that is not there, and explains a mistake.
        None if output.stderr.is_empty() && output.status.code() == Some(1) => Found::Ended,
        None => Found::Unknown,
    }
}

#[cfg(not(unix))]
fn own_place() -> Option<String> {
    None
}

#[cfg(not(unix))]
fn look(_: u32) -> Found {
    Found::Unknown
}

#[cfg(all(test, unix))]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::process::Command;

    use super::*;

    #[test]
    fn a_process_runs_until_it_ends_even_if_nobody_looked_after_it() {
        let mut child = Command::new("sleep").arg("600").spawn().unwrap();
        let pid = child.id();
        let began = started(pid).unwrap();
        assert!(matches!(ask_ps(pid), Found::Running(text) if text.len() > 10));
        assert_eq!(is_running(pid, &began), Some(true));
        // Another process had this number before.
        let place = began.split_once(' ').unwrap().0;
        assert_eq!(is_running(pid, &format!("{place} 1")), Some(false));
        assert_eq!(is_running(pid, "pid:[1] 1"), None, "in a container");
        child.kill().unwrap();
        while is_running(pid, &began) == Some(true) {
            std::thread::yield_now();
        }
        assert_eq!(is_running(pid, &began), Some(false), "not waited for");
        assert!(matches!(ask_ps(pid), Found::Ended));
        child.wait().unwrap();
        assert_eq!(is_running(pid, &began), Some(false));
        assert!(matches!(ask_ps(pid), Found::Ended));
    }
}
