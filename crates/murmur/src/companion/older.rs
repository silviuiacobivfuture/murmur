//! A desktop part of another version. i3 starts it at the login, so after an update the old one
//! would go on until the next login, without the boxes and the keys of the new version. There is
//! never a second one: the lock decides, and whoever holds it leaves first.
//!
//! - Since 0.9 it starts itself again with the new program, once the daemon has another version.
//! - One of 0.8 or older does not know that, so the new daemon ends it and starts its own.
//!
//! What was pasted last stays on the clipboard in both cases: a process of its own keeps it.

#[cfg(unix)]
use std::time::Duration;
use std::{
    fs::{self, File},
    io::{Seek, Write},
    path::{Path, PathBuf},
    time::SystemTime,
};

use super::lock_file;

pub(crate) const VERSION: &str = env!("CARGO_PKG_VERSION");
#[cfg(target_os = "linux")]
const PATIENCE: Duration = Duration::from_secs(5);
/// So long the keys of the old one may take to be free again.
#[cfg(unix)]
const SETTLE: Duration = Duration::from_millis(300);

/// Says in the lock file who holds it. Older versions leave the file empty.
pub(super) fn note(mut lock: &File) {
    let _ = lock.set_len(0);
    let _ = lock.rewind();
    let _ = write!(lock, "{} {VERSION}", std::process::id());
}

/// The version in the lock file, if the process `pid` wrote it. Another one may be from before.
#[cfg(any(target_os = "linux", test))]
fn version_of(noted: &str, pid: u32) -> Option<String> {
    let (by, version) = noted.split_once(' ')?;
    (by.parse() == Ok(pid)).then(|| version.trim().to_owned())
}

/// How the desktop part stands. `None` if none runs, or if that cannot be told.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Standing {
    Current,
    /// It is from before, and goes by itself or is replaced in a moment.
    Leaves,
    /// It is from before, and was started from another place. So it is left alone.
    #[cfg_attr(
        not(target_os = "linux"),
        allow(dead_code, reason = "elsewhere only the service starts it")
    )]
    Foreign,
}

pub(crate) fn standing() -> Option<Standing> {
    if !super::is_running() {
        return None;
    }
    let noted = fs::read_to_string(lock_file()).unwrap_or_default();
    #[cfg(target_os = "linux")]
    if let Some(holder) = linux::holder() {
        return Some(match version_of(&noted, holder) {
            Some(version) if version == VERSION => Standing::Current,
            Some(_) => Standing::Leaves,
            None if linux::is_ours(holder) => Standing::Leaves,
            None => Standing::Foreign,
        });
    }
    // Elsewhere only the service starts it, and it ends with the service.
    Some(match noted.split_once(' ') {
        Some((_, version)) if version.trim() != VERSION => Standing::Leaves,
        _ => Standing::Current,
    })
}

/// Ends one of 0.8 or older, and returns what it knew about the desktop. `None` if there is
/// none, or if it looks after itself.
pub(crate) async fn take_place() -> Option<Vec<(String, String)>> {
    #[cfg(target_os = "linux")]
    {
        let holder = linux::holder()?;
        let noted = fs::read_to_string(lock_file()).unwrap_or_default();
        if version_of(&noted, holder).is_some() || !linux::is_ours(holder) {
            return None;
        }
        let desktop = linux::desktop_of(holder);
        linux::end(holder, PATIENCE).await.then_some(desktop)
    }
    #[cfg(not(target_os = "linux"))]
    None
}

/// The windows that go on with the version before. Only Linux says so: elsewhere a program that
/// runs keeps its file.
pub(crate) fn windows() -> Vec<u32> {
    #[cfg(target_os = "linux")]
    {
        linux::windows()
    }
    #[cfg(not(target_os = "linux"))]
    Vec::new()
}

/// Tells a program file from the one that an update puts in its place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Program {
    path: PathBuf,
    stamp: Option<(u64, Option<SystemTime>)>,
}

impl Program {
    pub(super) fn current() -> Option<Self> {
        let path = std::env::current_exe().ok()?;
        let stamp = stamp(&path);
        Some(Self { path, stamp })
    }

    /// An uninstall takes it away, while an update puts another one there.
    pub(super) fn is_gone(&self) -> bool {
        matches!(self.path.try_exists(), Ok(false))
    }

    /// Whether another one is there now. Without that, starting again would change nothing.
    pub(super) fn is_replaced(&self) -> bool {
        let now = stamp(&self.path);
        now.is_some() && now != self.stamp
    }

    /// Becomes the new one, with the same place on the desktop and the same parent. Returns
    /// only where that is not possible: then whoever started this one starts it again.
    pub(super) fn become_it(&self) {
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            std::thread::sleep(SETTLE);
            let _ = std::process::Command::new(&self.path).arg("desktop").exec();
        }
    }
}

fn stamp(path: &Path) -> Option<(u64, Option<SystemTime>)> {
    let about = fs::metadata(path).ok()?;
    Some((about.len(), about.modified().ok()))
}

#[cfg(target_os = "linux")]
mod linux {
    use std::{fs, path::PathBuf, time::Duration};

    use murmur_client::instances::{is_running, started};

    use super::lock_file;
    use crate::background::WANTED;

    /// The desktop part that has the lock file open. A process that only looks at the lock is
    /// no desktop part.
    pub(super) fn holder() -> Option<u32> {
        let lock = fs::canonicalize(lock_file()).ok()?;
        let all = fs::read_dir("/proc").ok()?.flatten();
        let mut all = all.filter_map(|entry| entry.file_name().to_str()?.parse().ok());
        all.find(|pid| {
            let own = *pid == std::process::id();
            !own && word(*pid, 1).as_deref() == Some("desktop") && has_open(*pid, &lock)
        })
    }

    pub(super) fn windows() -> Vec<u32> {
        let all = fs::read_dir("/proc").into_iter().flatten().flatten();
        let all = all.filter_map(|entry| entry.file_name().to_str()?.parse().ok());
        let is_old = |pid: &u32| {
            let program = fs::read_link(format!("/proc/{pid}/exe"));
            let program = program.is_ok_and(|it| it.to_string_lossy().ends_with(" (deleted)"));
            program && word(*pid, 1).as_deref() == Some("ui") && is_ours(*pid)
        };
        all.filter(is_old).collect()
    }

    fn has_open(pid: u32, file: &PathBuf) -> bool {
        let files = fs::read_dir(format!("/proc/{pid}/fd"))
            .into_iter()
            .flatten();
        let mut files = files.flatten();
        files.any(|one| fs::read_link(one.path()).is_ok_and(|path| path == *file))
    }

    fn word(pid: u32, at: usize) -> Option<String> {
        let line = fs::read(format!("/proc/{pid}/cmdline")).ok()?;
        let word = line.split(|byte| *byte == 0).nth(at)?;
        Some(String::from_utf8_lossy(word).into_owned())
    }

    /// Whether it was started from the place where this program is. After an update the system
    /// says that its file was deleted.
    pub(super) fn is_ours(pid: u32) -> bool {
        let Ok(program) = fs::read_link(format!("/proc/{pid}/exe")) else {
            return false;
        };
        let program = program.to_string_lossy();
        let program = PathBuf::from(program.trim_end_matches(" (deleted)"));
        let own = std::env::current_exe().unwrap_or_default();
        program == own
    }

    pub(super) fn desktop_of(pid: u32) -> Vec<(String, String)> {
        let all = fs::read(format!("/proc/{pid}/environ")).unwrap_or_default();
        let all = all.split(|byte| *byte == 0).filter_map(|one| {
            let (name, value) = std::str::from_utf8(one).ok()?.split_once('=')?;
            let is_wanted = WANTED.contains(&name) && !value.is_empty();
            is_wanted.then(|| (name.to_owned(), value.to_owned()))
        });
        all.collect()
    }

    /// Only this process, and not those that it started: one of them keeps the clipboard.
    pub(super) async fn end(pid: u32, patience: Duration) -> bool {
        let Some(began) = started(pid) else {
            return true;
        };
        let number = i32::try_from(pid).ok();
        let Some(number) = number.and_then(rustix::process::Pid::from_raw) else {
            return false;
        };
        if rustix::process::kill_process(number, rustix::process::Signal::TERM).is_err() {
            return false;
        }
        let begun = std::time::Instant::now();
        while is_running(pid, &began) != Some(false) {
            if begun.elapsed() > patience {
                return false;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_holder_itself_says_its_version() {
        assert_eq!(version_of("12 0.9.0", 12).as_deref(), Some("0.9.0"));
        // Left by one that ended, and the one of now is older and wrote nothing.
        for noted in ["", "12 0.9.0", "x 0.9.0", "13"] {
            assert_eq!(version_of(noted, 13), None, "{noted}");
        }
    }

    #[test]
    fn a_program_is_replaced_once_another_file_is_there() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("murmur");
        fs::write(&path, "one").unwrap();
        let program = Program {
            stamp: stamp(&path),
            path: path.clone(),
        };
        assert!(!program.is_replaced() && !program.is_gone());
        fs::write(&path, "the other").unwrap();
        assert!(program.is_replaced());
        fs::remove_file(&path).unwrap();
        assert!(program.is_gone() && !program.is_replaced());
    }
}
