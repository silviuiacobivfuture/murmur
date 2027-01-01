//! Opens a transcript, and nothing else. This is the only place that turns what
//! another machine asks for into a file, so every opening is checked anew.

use std::{
    fs::{self, File},
    io,
    path::{Component, Path, PathBuf},
};

/// Where Claude Code keeps the transcripts of all projects.
const PROJECTS: &str = "projects";
const MAX_ID: usize = 64;

/// A transcript that is open, and where those of its subagents are.
#[derive(Debug)]
pub(super) struct Found {
    pub(super) file: File,
    pub(super) subagents: PathBuf,
    pub(super) is_subagent: bool,
}

/// Whether a path has the form that Claude Code uses for this instance. It says
/// nothing about what is there.
pub(super) fn is_plausible(path: &Path, claude_session: &str) -> bool {
    let is_id = |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_');
    let has_name = path.file_name().and_then(|name| name.to_str())
        == Some(format!("{claude_session}.jsonl").as_str());
    let mut folders = path.parent().into_iter().flat_map(Path::components);
    (1..=MAX_ID).contains(&claude_session.len())
        && claude_session.bytes().all(is_id)
        && has_name
        && path.is_absolute()
        && folders.any(|part| part.as_os_str() == PROJECTS)
}

/// The ID of a subagent becomes part of a file name.
pub(super) fn is_subagent_id(id: &str) -> bool {
    (1..=MAX_ID).contains(&id.len())
        && id
            .bytes()
            .all(|byte| byte.is_ascii_digit() || byte.is_ascii_lowercase())
}

/// Opens the transcript of an instance, or of one of its subagents. `None` if
/// there is none, or if it is not what it should be.
pub(super) fn open(path: &Path, claude_session: &str, subagent: Option<&str>) -> Option<Found> {
    // The folder of Claude Code may be a link, but its target has to have the
    // right form as well.
    let real = fs::canonicalize(path).ok()?;
    if !is_plausible(&real, claude_session) {
        return None;
    }
    let file = open_plain(&real).ok()?;
    let subagents = real.with_extension("").join("subagents");
    let file = match subagent {
        None => file,
        Some(id) if is_subagent_id(id) => {
            open_plain(&subagents.join(format!("agent-{id}.jsonl"))).ok()?
        }
        Some(_) => return None,
    };
    Some(Found {
        file,
        subagents,
        is_subagent: subagent.is_some(),
    })
}

/// Opens the transcript of a closed instance, to add to its end.
pub(super) fn open_to_add(path: &Path, claude_session: &str) -> io::Result<File> {
    if !is_plausible(path, claude_session) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    open_as(path, true)
}

pub(super) fn open_plain(path: &Path) -> io::Result<File> {
    open_as(path, false)
}

/// Opens a regular file without following any link on the way, so it does not
/// matter whether something was replaced since the path was checked.
#[cfg(unix)]
fn open_as(path: &Path, to_add: bool) -> io::Result<File> {
    use std::os::unix::fs::MetadataExt;

    use rustix::fs::{Mode, OFlags, open, openat};

    // Folders above may be closed for reading, which `PATH` does not need.
    #[cfg(any(target_os = "linux", target_os = "android"))]
    const PASS: OFlags = OFlags::PATH;
    #[cfg(not(any(target_os = "linux", target_os = "android")))]
    const PASS: OFlags = OFlags::RDONLY;

    let access = match to_add {
        true => OFlags::RDWR | OFlags::APPEND,
        false => OFlags::RDONLY,
    };
    let folder = PASS | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let mut parts = path.components();
    if parts.next() != Some(Component::RootDir) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut at = open("/", folder, Mode::empty())?;
    let mut parts = parts.peekable();
    while let Some(part) = parts.next() {
        let Component::Normal(name) = part else {
            return Err(io::ErrorKind::InvalidInput.into());
        };
        let is_last = parts.peek().is_none();
        let flags = match is_last {
            // Opening a pipe would wait for its other end.
            true => access | OFlags::NONBLOCK | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            false => folder,
        };
        at = openat(&at, name, flags, Mode::empty())?;
    }
    let file = File::from(at);
    let found = file.metadata()?;
    // With a second name it could be any file of this user.
    if !found.is_file() || found.nlink() != 1 {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    Ok(file)
}

/// As above. Folders cannot be held open here, so the path is checked again once
/// the file is open. Its last part is never followed.
#[cfg(windows)]
fn open_as(path: &Path, to_add: bool) -> io::Result<File> {
    use std::os::windows::fs::OpenOptionsExt;

    const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;

    if !path.components().any(|part| part == Component::RootDir) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let file = fs::OpenOptions::new()
        .read(true)
        .append(to_add)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)?;
    if !file.metadata()?.is_file() || fs::canonicalize(path)? != path {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    Ok(file)
}

#[cfg(unix)]
#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use super::*;

    const ID: &str = "0a-1";

    /// A folder as Claude Code has it, with one transcript.
    fn stage() -> (tempfile::TempDir, PathBuf) {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().canonicalize().unwrap();
        fs::create_dir_all(root.join("projects/app/0a-1/subagents")).unwrap();
        let path = root.join("projects/app/0a-1.jsonl");
        fs::write(&path, "x").unwrap();
        fs::write(root.join("secret"), "secret").unwrap();
        (folder, path)
    }

    #[test]
    fn only_paths_of_the_right_form_are_plausible() {
        let good = "/home/ann/.claude/projects/app/0a-1.jsonl";
        assert!(is_plausible(Path::new(good), ID));
        for (path, session) in [
            ("projects/app/0a-1.jsonl", ID),
            ("/home/ann/other/0a-1.jsonl", ID),
            ("/home/ann/projects/app/0b.jsonl", ID),
            ("/home/ann/projects/app/0a-1", ID),
            ("/projects/a/../b.jsonl", "../b"),
            ("/projects/.jsonl", ""),
        ] {
            assert!(!is_plausible(Path::new(path), session), "{path}");
        }
    }

    #[test]
    fn links_open_only_a_real_transcript() {
        let (folder, path) = stage();
        assert!(open(&path, ID, None).is_some());
        let root = path.ancestors().nth(3).unwrap();

        // Somebody may keep the whole folder elsewhere.
        symlink(root.join("projects"), folder.path().join("linked")).unwrap();
        let linked = folder.path().join("linked/app/0a-1.jsonl");
        assert!(open(&linked, ID, None).is_some());

        for make in [symlink::<PathBuf, &PathBuf>, fs::hard_link] {
            fs::remove_file(&path).unwrap();
            make(root.join("secret"), &path).unwrap();
            assert!(open(&path, ID, None).is_none());
        }
    }

    #[test]
    fn what_is_no_file_is_not_opened() {
        let (_folder, path) = stage();
        fs::remove_file(&path).unwrap();
        assert!(open(&path, ID, None).is_none());
        fs::create_dir(&path).unwrap();
        assert!(open(&path, ID, None).is_none());
        fs::remove_dir(&path).unwrap();
        let made = std::process::Command::new("mkfifo").arg(&path).status();
        assert!(made.unwrap().success());
        // It would wait here if pipes were opened as usual.
        assert!(open(&path, ID, None).is_none());
    }

    #[test]
    fn a_subagent_is_only_ever_beside_its_transcript() {
        let (_folder, path) = stage();
        let folder = path.with_extension("").join("subagents");
        fs::write(folder.join("agent-a1.jsonl"), "x").unwrap();
        fs::write(path.with_file_name("other.jsonl"), "x").unwrap();
        assert!(open(&path, ID, Some("a1")).unwrap().is_subagent);
        for id in ["", "a2", "../a1", "a1/../a1", "A1", "a\0", &"a".repeat(65)] {
            assert!(open(&path, ID, Some(id)).is_none(), "{id:?}");
        }
        symlink("../../other.jsonl", folder.join("agent-b1.jsonl")).unwrap();
        assert!(open(&path, ID, Some("b1")).is_none());
        // Not even if the whole folder is somewhere else.
        let moved = path.with_file_name("moved");
        fs::rename(&folder, &moved).unwrap();
        symlink(&moved, &folder).unwrap();
        assert!(open(&path, ID, Some("a1")).is_none());
    }

    /// The path is checked, and then a folder of it becomes a link.
    #[test]
    fn replacing_a_folder_after_the_check_gains_nothing() {
        let (_folder, path) = stage();
        let project = path.parent().unwrap().to_owned();
        let evil = project.with_file_name("evil");
        fs::create_dir(&evil).unwrap();
        fs::write(evil.join("0a-1.jsonl"), "evil").unwrap();
        fs::rename(&project, project.with_file_name("away")).unwrap();
        symlink(&evil, &project).unwrap();
        assert!(open_plain(&path).is_err());
    }
}
