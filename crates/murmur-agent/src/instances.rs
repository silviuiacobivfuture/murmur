//! Remembers which session each Claude process is in.
//!
//! An MCP server keeps the `CLAUDE_CODE_SESSION_ID` it was started with, but
//! `/clear`, `/resume` and `--continue` change the session of the running
//! process. Hooks always know the current one, so they note it here under the
//! process ID, where the MCP server looks it up. The note also passes the
//! session's title, which only hooks receive, to the `/murmur` skill.

use std::{fs, path::PathBuf};

use serde::{Deserialize, Serialize};

use crate::Context;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Note {
    pub(crate) claude_session: String,
    pub(crate) title: Option<String>,
}

/// Next to the daemon's socket, in a folder only this user can open. Windows
/// pipes have no folder, and there an MCP server cannot learn its parent.
fn path(context: &Context) -> Option<PathBuf> {
    if cfg!(windows) {
        return None;
    }
    let folder = context.socket.parent()?.join("instances");
    Some(folder.join(format!("{}.json", context.claude_pid?)))
}

pub(crate) fn read(context: &Context) -> Option<Note> {
    serde_json::from_slice(&fs::read(path(context)?).ok()?).ok()
}

/// Failing to write only matters after `/clear` or `/resume`, and must not
/// disturb Claude, so errors are ignored.
pub(crate) fn write(context: &Context, note: &Note) {
    let Some(path) = path(context) else { return };
    if read(context).as_ref() == Some(note) {
        return;
    }
    let (Some(folder), Ok(json)) = (path.parent(), serde_json::to_vec(note)) else {
        return;
    };
    let _ = fs::create_dir_all(folder);
    // Replaced in one step, so that a reader never sees half a note.
    let draft = path.with_extension(format!("{}.tmp", std::process::id()));
    if fs::write(&draft, json).is_ok() {
        let _ = fs::rename(&draft, &path);
    }
}

pub(crate) fn remove(context: &Context) {
    if let Some(path) = path(context) {
        let _ = fs::remove_file(path);
    }
}

/// The session the Claude process is in now.
pub(crate) fn current_session(context: &Context) -> Option<String> {
    read(context)
        .map(|note| note.claude_session)
        .or_else(|| context.claude_session.clone())
}

/// Returns once the Claude process has ended, where that can be observed.
pub(crate) async fn claude_ended(context: &Context) {
    let started_by = crate::context::parent();
    loop {
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        let Some(pid) = context.claude_pid else {
            continue;
        };
        let ended = if cfg!(target_os = "linux") {
            !std::path::Path::new("/proc").join(pid.to_string()).exists()
        } else {
            // An orphaned process gets a new parent.
            started_by == Some(pid) && crate::context::parent() != started_by
        };
        if ended {
            return;
        }
    }
}
