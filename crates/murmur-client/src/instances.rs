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

/// Next to the daemon's socket, in a folder only this user can open. A Windows
/// pipe has no folder, so there it is one with the pipe's name in the user's own
/// data, or daemons with different pipes would share it.
pub fn folder(socket: &Path) -> Option<PathBuf> {
    if cfg!(windows) {
        let data = std::env::var_os("LOCALAPPDATA").filter(|data| !data.is_empty())?;
        let folder = PathBuf::from(data).join("murmur").join("instances");
        return Some(folder.join(socket.file_name()?));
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

/// Whether nothing runs under this ID. `None` if that cannot be told.
pub fn has_ended(pid: u32) -> Option<bool> {
    match look(pid) {
        Found::Running(_) => Some(false),
        Found::Ended => Some(true),
        Found::Unknown => None,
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

/// The process that started this one, if it still runs.
#[cfg(unix)]
pub fn parent() -> Option<u32> {
    Some(std::os::unix::process::parent_id())
}

/// The process that started this one, if it still runs. The system does not say
/// when that ended, so its number may belong to a later one by now.
#[cfg(windows)]
pub fn parent() -> Option<u32> {
    let own = std::process::id();
    let (parent, _) = listed(own)?;
    (began(parent)? <= began(own)?).then_some(parent)
}

/// The parent of a process that runs, and the name of its program.
#[cfg(windows)]
pub(crate) fn listed(pid: u32) -> Option<(u32, String)> {
    use winsafe::{HPROCESSLIST, co};

    let mut all = HPROCESSLIST::CreateToolhelp32Snapshot(co::TH32CS::SNAPPROCESS, None).ok()?;
    // Ends at this one, since winsafe forgets to close a list read to its end.
    all.iter_processes().find_map(|process| {
        let process = process.ok()?;
        let name = || process.szExeFile().to_string();
        (process.th32ProcessID == pid).then(|| (process.th32ParentProcessID, name()))
    })
}

/// To compare two processes. `None` if one ended, or if that cannot be told.
#[cfg(windows)]
pub(crate) fn began(pid: u32) -> Option<u64> {
    started(pid)?.split_once(' ')?.1.parse().ok()
}

#[cfg(windows)]
fn own_place() -> Option<String> {
    Some("windows".into())
}

/// Asks the system itself, which takes microseconds. A program that lists
/// processes takes far longer there, and could flash a window.
#[cfg(windows)]
fn look(pid: u32) -> Found {
    use winsafe::{HPROCESS, co};

    let access = co::PROCESS::QUERY_LIMITED_INFORMATION | co::PROCESS::SYNCHRONIZE;
    let process = match HPROCESS::OpenProcess(access, false, pid) {
        Ok(process) => process,
        // What it says about a number that no process has.
        Err(co::ERROR::INVALID_PARAMETER) => return Found::Ended,
        Err(_) => return Found::Unknown,
    };
    // One that ended can still be opened while another program holds on to it.
    match process.WaitForSingleObject(Some(0)) {
        Ok(co::WAIT::OBJECT_0) => Found::Ended,
        Ok(co::WAIT::TIMEOUT) => match process.GetProcessTimes() {
            Ok((began, ..)) => Found::Running(format!("windows {}", u64::from(began))),
            Err(_) => Found::Unknown,
        },
        _ => Found::Unknown,
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::process::{Command, Stdio};

    use super::*;

    /// A process that does nothing for ten minutes.
    fn sleeper() -> Command {
        let (program, arguments) = match cfg!(windows) {
            true => ("ping", &["-n", "600", "127.0.0.1"][..]),
            false => ("sleep", &["600"][..]),
        };
        let mut command = Command::new(program);
        command.args(arguments).stdout(Stdio::null());
        command
    }

    #[cfg(windows)]
    #[test]
    fn each_daemon_has_a_folder_of_its_own() {
        let one = folder(Path::new(r"\\.\pipe\murmur-one")).unwrap();
        assert!(one.ends_with(r"murmur\instances\murmur-one"), "{one:?}");
        assert_ne!(Some(one), folder(Path::new(r"\\.\pipe\murmur-two")));
    }

    #[cfg(windows)]
    #[test]
    fn asking_is_quick_and_what_belongs_to_the_system_is_not_taken_for_ended() {
        let own = std::process::id();
        let began = started(own).unwrap();
        let asked = std::time::Instant::now();
        for _ in 0..1000 {
            assert_eq!(is_running(own, &began), Some(true));
        }
        let took = asked.elapsed();
        println!("1000 looks took {took:?}");
        assert!(took.as_secs() < 2, "{took:?}");
        // The process called System.
        assert_ne!(has_ended(4), Some(true));
    }

    /// Runs in a process of its own, which the next test starts.
    #[test]
    #[ignore = "it is part of the next one"]
    fn tell_the_parent() {
        println!("parent {}", parent().unwrap());
    }

    #[test]
    fn a_process_knows_which_one_started_it() {
        let mut child = Command::new(std::env::current_exe().unwrap());
        child.args(["--ignored", "--nocapture", "tell_the_parent"]);
        let said = String::from_utf8(child.output().unwrap().stdout).unwrap();
        let own = format!("parent {}", std::process::id());
        assert!(said.lines().any(|line| line.ends_with(&own)), "{said}");
    }

    #[test]
    fn a_process_runs_until_it_ends_even_if_nobody_looked_after_it() {
        let mut child = sleeper().spawn().unwrap();
        let pid = child.id();
        let began = started(pid).unwrap();
        #[cfg(unix)]
        assert!(matches!(ask_ps(pid), Found::Running(text) if text.len() > 10));
        assert_eq!(has_ended(pid), Some(false));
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
        assert_eq!(has_ended(pid), Some(true));
        #[cfg(unix)]
        assert!(matches!(ask_ps(pid), Found::Ended));
        child.wait().unwrap();
        // Windows keeps the number while somebody holds on to the process.
        drop(child);
        assert_eq!(is_running(pid, &began), Some(false));
        #[cfg(unix)]
        assert!(matches!(ask_ps(pid), Found::Ended));
    }
}
