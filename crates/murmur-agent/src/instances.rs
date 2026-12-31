//! Remembers which session each Claude process is in.
//!
//! An MCP server keeps the `CLAUDE_CODE_SESSION_ID` it was started with, but
//! `/clear`, `/resume` and `--continue` change the session of the running
//! process. Hooks always know the current one, so they note it here under the
//! process ID, where the MCP server looks it up. The note also passes the
//! session's title, which only hooks receive, to the `/murmur` skill.

use std::{fs, path::PathBuf, time::Duration};

pub(crate) use murmur_client::instances::Note;
use murmur_client::instances::{folder, has_ended, is_running, notes, parent, started};

use crate::Context;

/// Long after the daemon has seen that a Claude was killed.
const OLD: Duration = Duration::from_secs(30 * 24 * 60 * 60);

fn path(context: &Context) -> Option<PathBuf> {
    let folder = folder(&context.socket)?;
    Some(folder.join(format!("{}.json", context.claude_pid?)))
}

pub(crate) fn read(context: &Context) -> Option<Note> {
    let note: Note = serde_json::from_slice(&fs::read(path(context)?).ok()?).ok()?;
    // One that was killed leaves its note to whoever gets its number next.
    let is_other = |began: &String| is_running(context.claude_pid?, began).map(|is| !is);
    let is_other = note.started.as_ref().and_then(is_other).unwrap_or(false);
    (!is_other).then_some(note)
}

/// Failing to write only matters after `/clear` or `/resume`, and must not
/// disturb Claude, so errors are ignored.
pub(crate) fn write(context: &Context, note: &Note) {
    let Some(path) = path(context) else { return };
    let note = &Note {
        started: context.claude_pid.and_then(started),
        ..note.clone()
    };
    if read(context).as_ref() == Some(note) {
        return;
    }
    let (Some(folder), Ok(json)) = (path.parent(), serde_json::to_vec(note)) else {
        return;
    };
    let _ = fs::create_dir_all(folder);
    // Replaced in one step, so that a reader never sees half a note.
    let draft = path.with_extension(format!("{}.tmp", std::process::id()));
    let is_new = !path.exists();
    if fs::write(&draft, json).is_ok() {
        let _ = fs::rename(&draft, &path);
    }
    // Elsewhere the system clears the folder itself.
    if cfg!(windows) && is_new {
        clean(context);
    }
}

/// Removes what Claudes left that were killed long ago.
fn clean(context: &Context) {
    let Some(folder) = folder(&context.socket) else {
        return;
    };
    for (pid, note) in notes(&context.socket) {
        let file = folder.join(format!("{pid}.json"));
        let written = fs::metadata(&file).and_then(|file| file.modified());
        let is_old = written.is_ok_and(|at| at.elapsed().is_ok_and(|age| age > OLD));
        let began = note.started.as_deref();
        if is_old && began.and_then(|began| is_running(pid, began)) == Some(false) {
            let _ = fs::remove_file(file);
        }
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
    let is_quick = cfg!(any(target_os = "linux", windows));
    let started_by = if is_quick { None } else { parent() };
    let began = context.claude_pid.filter(|_| is_quick).and_then(started);
    loop {
        tokio::time::sleep(Duration::from_secs(2)).await;
        let Some(pid) = context.claude_pid else {
            continue;
        };
        let ended = if is_quick {
            match &began {
                // Another process may have its number by now.
                Some(began) => is_running(pid, began) == Some(false),
                None => has_ended(pid) == Some(true),
            }
        } else {
            // An orphaned process gets a new parent.
            started_by == Some(pid) && parent() != started_by
        };
        if ended {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::{
        process::{Command, Stdio},
        time::SystemTime,
    };

    use super::*;

    #[test]
    fn only_old_notes_of_ended_claudes_are_removed() {
        // Windows keeps notes elsewhere, where only the name has to differ.
        let home = tempfile::tempdir().unwrap();
        let socket = match cfg!(windows) {
            true => format!(r"\\.\pipe\murmur-clean-{}", std::process::id()).into(),
            false => home.path().join("daemon.sock"),
        };
        let context = Context {
            socket,
            claude_session: None,
            claude_pid: None,
            folder: PathBuf::new(),
            launcher: None,
            start_key: None,
            has_terminal: true,
            texts: Default::default(),
        };
        let folder = folder(&context.socket).unwrap();
        fs::create_dir_all(&folder).unwrap();
        let own = std::process::id();
        let began = started(own).unwrap();
        let place = began.split_once(' ').unwrap().0;
        let ended = || {
            let mut child = Command::new(std::env::current_exe().unwrap());
            let mut child = child.arg("--list").stdout(Stdio::null()).spawn().unwrap();
            child.wait().unwrap();
            child.id()
        };
        let put = |pid: u32, session: &str, started: Option<String>, age: Duration| {
            let note = Note {
                claude_session: session.into(),
                title: None,
                started,
            };
            let file = folder.join(format!("{pid}.json"));
            fs::write(&file, serde_json::to_vec(&note).unwrap()).unwrap();
            let file = fs::File::options().write(true).open(file).unwrap();
            file.set_modified(SystemTime::now() - age).unwrap();
        };
        put(own, "runs", Some(began.clone()), OLD * 2);
        put(ended(), "ended", Some(format!("{place} 1")), OLD * 2);
        put(ended(), "lately", Some(format!("{place} 1")), OLD / 2);
        put(ended(), "unknown", None, OLD * 2);
        clean(&context);
        let mut left: Vec<_> = notes(&context.socket)
            .into_iter()
            .map(|(_, note)| note.claude_session)
            .collect();
        left.sort();
        assert_eq!(left, ["lately", "runs", "unknown"]);
        fs::remove_dir_all(folder).unwrap();
    }
}
