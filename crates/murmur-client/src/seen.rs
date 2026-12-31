//! What hooks saw of the tools of a Claude: when it used one, changed a file or ran a
//! command. Kept beside the note of its process, on its own machine, and only as long as
//! that runs. The daemon asks for it when an agent says that it tried or checked
//! something. It helps honest agents, and cannot stop a program that lies.

use std::{
    fs::{self, OpenOptions},
    io::Write as _,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use crate::instances::{folder, notes};

/// Older lines go once the file is longer than this, in bytes.
const MOST: u64 = 64 * 1024;
const KEPT: usize = 100;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Used {
    /// In Unix milliseconds.
    pub at: u64,
    pub claude_session: String,
    pub what: Tool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tool {
    /// Only that the hook works.
    None,
    Other,
    /// It changed a file.
    Edit,
    /// The command with this mark ended well, and not in the background.
    Ran(u64),
    /// The same one failed.
    Failed(u64),
}

/// Tells one command from another. The command itself can hold a key, so no file has it.
pub fn mark(command: &str) -> u64 {
    // FNV-1a, which is the same in every version of murmur.
    let bytes = command.trim().bytes();
    bytes.fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

fn path(socket: &Path, pid: u32) -> Option<PathBuf> {
    Some(folder(socket)?.join(format!("{pid}.tools")))
}

/// Several hooks can write at once, so each only adds a line. If that fails, murmur knows
/// less, and Claude is not disturbed.
pub fn note(socket: &Path, pid: u32, used: &Used) {
    let (Some(path), Ok(mut line)) = (path(socket, pid), serde_json::to_vec(used)) else {
        return;
    };
    line.push(b'\n');
    if fs::metadata(&path).is_ok_and(|file| file.len() > MOST) {
        shorten(&path);
    }
    let mut options = OpenOptions::new();
    options.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    if let Ok(mut file) = options.open(&path) {
        let _ = file.write_all(&line);
    }
}

fn shorten(path: &Path) {
    let Ok(text) = fs::read_to_string(path) else {
        return;
    };
    let lines: Vec<_> = text.lines().collect();
    let last = lines.get(lines.len().saturating_sub(KEPT)..);
    let last = last.unwrap_or_default().join("\n") + "\n";
    let draft = path.with_extension(format!("{}.draft", std::process::id()));
    if fs::write(&draft, last).is_ok() {
        let _ = fs::rename(&draft, path);
    }
}

/// Everything known about the Claude with this session, oldest first. `None` if its hooks
/// never said anything, as with an old plugin: then nothing can be concluded.
pub fn used(socket: &Path, claude_session: &str) -> Option<Vec<Used>> {
    let all = notes(socket).into_iter();
    let its = all.filter(|(_, note)| note.claude_session == claude_session);
    let texts = its.filter_map(|(pid, _)| fs::read_to_string(path(socket, pid)?).ok());
    let mut lines: Vec<_> = texts
        .flat_map(|text| {
            let read = text.lines().map(serde_json::from_str::<Used>);
            read.flatten().collect::<Vec<_>>()
        })
        .filter(|used| used.claude_session == claude_session)
        .collect();
    lines.sort_by_key(|used| used.at);
    (!lines.is_empty()).then_some(lines)
}

pub fn forget(socket: &Path, pid: u32) {
    if let Some(path) = path(socket, pid) {
        let _ = fs::remove_file(path);
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::instances::Note;

    #[test]
    fn lines_are_kept_by_session_and_never_grow_for_ever() {
        let home = tempfile::tempdir().unwrap();
        let socket = home.path().join("d.sock");
        let folder = folder(&socket).unwrap();
        fs::create_dir_all(&folder).unwrap();
        let session = Note {
            claude_session: "s1".into(),
            ..Note::default()
        };
        let json = serde_json::to_vec(&session).unwrap();
        fs::write(folder.join("7.json"), json).unwrap();
        assert_eq!(used(&socket, "s1"), None);
        let one = |at, session: &str| Used {
            at,
            claude_session: session.into(),
            what: Tool::Ran(mark(" scripts/check.sh\n")),
        };
        for at in 0..2_000 {
            note(&socket, 7, &one(at, "s1"));
        }
        note(&socket, 7, &one(9_999, "before"));
        let known = used(&socket, "s1").unwrap();
        assert_eq!(known.last(), Some(&one(1_999, "s1")));
        assert!(known.len() < 1_500, "{}", known.len());
        assert_eq!(
            known.last().unwrap().what,
            Tool::Ran(mark("scripts/check.sh"))
        );
        assert_eq!(used(&socket, "s2"), None);
        forget(&socket, 7);
        assert_eq!(used(&socket, "s1"), None);
    }
}
