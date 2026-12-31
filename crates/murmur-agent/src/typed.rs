//! What the Human typed after `/murmur`.
//!
//! Only the hook sees the prompt as it was typed, so it notes the words here
//! and the skill's command takes them, once. An agent that runs the skill's
//! command itself finds nothing, and no shell ever sees the words.

use std::{fs, path::PathBuf, time::Duration};

use crate::{AgentError, Context, instances};

/// The command follows the hook at once.
const FRESH: Duration = Duration::from_secs(60);

/// Takes the words of the `/murmur` the Human just typed, with the session of that Claude.
pub fn take_typed(context: &Context) -> Result<(String, String), AgentError> {
    let session = context
        .claude_session
        .clone()
        .or_else(|| instances::current_session(context))
        .ok_or(AgentError::NoInstance)?;
    let path = path(context, &session).ok_or(AgentError::NotTyped)?;
    let age = fs::metadata(&path)
        .and_then(|data| data.modified())
        .map(|time| time.elapsed().unwrap_or_default());
    let words = fs::read_to_string(&path);
    let _ = fs::remove_file(&path);
    match (age, words) {
        (Ok(age), Ok(words)) if age < FRESH => Ok((session, words)),
        _ => Err(AgentError::NotTyped),
    }
}

pub(crate) fn note(context: &Context, session: &str, prompt: &str) {
    let (Some(words), Some(path)) = (words(prompt), path(context, session)) else {
        return;
    };
    if let Some(folder) = path.parent() {
        let _ = fs::create_dir_all(folder);
    }
    let _ = fs::write(path, words);
}

/// Only a prompt that is the command itself counts, not one that mentions it.
fn words(prompt: &str) -> Option<&str> {
    let prompt = prompt.trim();
    let end = prompt.find(char::is_whitespace).unwrap_or(prompt.len());
    let (command, words) = prompt.split_at(end);
    matches!(command, "/murmur" | "/murmur:murmur").then(|| words.trim())
}

fn path(context: &Context, session: &str) -> Option<PathBuf> {
    let is_plain = |c: char| c.is_ascii_alphanumeric() || c == '-';
    if session.is_empty() || !session.chars().all(is_plain) {
        return None;
    }
    // A Windows pipe has no folder.
    let folder = if cfg!(windows) {
        PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("murmur")
    } else {
        context.socket.parent()?.to_owned()
    };
    Some(folder.join("instances").join(format!("{session}.typed")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_command_itself_counts() {
        assert_eq!(words("/murmur"), Some(""));
        assert_eq!(
            words(" /murmur:murmur send a@b don't\nstop "),
            Some("send a@b don't\nstop")
        );
        for prompt in ["", "/murmurs", "run /murmur approvals", "/other /murmur"] {
            assert_eq!(words(prompt), None, "{prompt:?}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn words_are_taken_once_and_only_by_their_session() {
        let folder = tempfile::tempdir().unwrap();
        let context = |session: &str| Context {
            socket: folder.path().join("daemon.sock"),
            claude_session: Some(session.into()),
            claude_pid: None,
            folder: PathBuf::new(),
            launcher: None,
            start_key: None,
            has_terminal: true,
            texts: Default::default(),
        };
        note(&context("s1"), "s1", "/murmur approvals allow a-1");
        assert!(take_typed(&context("s2")).is_err());
        let (_, words) = take_typed(&context("s1")).unwrap();
        assert_eq!(words, "approvals allow a-1");
        assert!(take_typed(&context("s1")).is_err());
        // A session ID is part of a file name.
        note(&context("s1"), "../s1", "/murmur");
        assert!(!folder.path().join("s1.typed").exists());
    }
}
