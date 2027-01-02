//! How murmur ended the last time, if nobody stopped it: what it left itself, and what the
//! system says.

use std::{path::Path, process::Stdio, time::Duration};

use murmur_proto::{LogLevel, LogPart, LogRecord};
use tokio::{process::Command, time::timeout};

use crate::log::{Journal, WHY, record};

/// Where in its own code murmur failed. Without the words of the failure: they can have
/// anything in them.
const FAILED: &str = "failed.txt";
const PATIENCE: Duration = Duration::from_secs(10);

/// For the program around the daemon: writes the place of a failure to a file, which the
/// next start reads. The log itself may not be able to write any more then.
pub fn note_failures(folder: &Path) {
    let file = folder.join(crate::log::FOLDER).join(FAILED);
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if let Some(place) = info.location() {
            let _ = std::fs::write(&file, format!("{}:{}", place.file(), place.line()));
        }
        before(info);
    }));
}

/// Takes it, so that it explains only one end.
pub(crate) fn failed_at(folder: &Path) -> Option<String> {
    let file = folder.join(FAILED);
    let place = std::fs::read_to_string(&file).ok()?;
    let _ = std::fs::remove_file(&file);
    let is_plain = |c: &char| c.is_ascii_alphanumeric() || "/\\._-:".contains(*c);
    let place: String = place.chars().filter(is_plain).take(200).collect();
    // The folder in which murmur was built is of no use.
    let short = place.rfind("crates/").map_or(&*place, |at| &place[at..]);
    (!short.is_empty()).then(|| short.to_owned())
}

/// Whether the computer shuts down or starts again now. Only Linux says it early enough.
pub(crate) async fn is_shutdown() -> bool {
    if !cfg!(target_os = "linux") {
        return false;
    }
    let said = say("systemctl", &["is-system-running"]).await;
    said.is_some_and(|said| said.trim() == "stopping")
}

/// Looks for the reason after an end without a stop, and writes it down. The others have it
/// then too, instead of what they guessed.
pub(crate) async fn explain(journal: Journal) {
    let Some(unclean) = journal.unclean() else {
        return;
    };
    let why = match (&unclean.failed_at, unclean.is_new_boot) {
        (Some(place), _) => format!("murmur failed in its own code at {place}"),
        (None, true) => match system_end().await {
            Some(end) => end.into(),
            None => "The computer started again, and nothing says why it ended before".into(),
        },
        (None, false) => match memory_ran_out(unclean.last).await {
            true => "The memory was full, and the system ended murmur".into(),
            false => "Something ended murmur, while the computer ran on".into(),
        },
    };
    journal.write(LogRecord {
        about: WHY.into(),
        ..record(
            LogLevel::Warning,
            LogPart::Murmur,
            format!("Why it was away: {why}"),
        )
    });
}

/// Whether the system ended a program since then to get memory.
async fn memory_ran_out(since: u64) -> bool {
    if !cfg!(target_os = "linux") {
        return false;
    }
    let since = format!("--since=@{}", since / 1000);
    let asked = ["-k", "-b", "-q", "-o", "cat", "-n", "2000", &since];
    let said = say("journalctl", &asked).await;
    said.is_some_and(|said| is_ended_for_memory(&said))
}

fn is_ended_for_memory(said: &str) -> bool {
    let is_it = |line: &str| line.contains("Killed process") && line.contains("(murmur");
    said.lines().any(is_it)
}

/// How the system itself ended before this start.
async fn system_end() -> Option<&'static str> {
    if cfg!(target_os = "linux") {
        let asked = ["-b", "-1", "-q", "-o", "cat", "-n", "300"];
        return of_linux(&say("journalctl", &asked).await?);
    }
    if cfg!(target_os = "macos") {
        let asked = [
            "show",
            "--last",
            "1h",
            "--style",
            "compact",
            "--predicate",
            "eventMessage CONTAINS \"Previous shutdown cause\"",
        ];
        return of_macos(&say("/usr/bin/log", &asked).await?);
    }
    let query = "/q:*[System[(EventID=41 or EventID=1074 or EventID=6008)]]";
    let asked = ["qe", "System", query, "/c:1", "/rd:true", "/f:xml"];
    of_windows(&say("wevtutil.exe", &asked).await?)
}

const POWER: &str = "The computer stopped without a shutdown: probably it lost its power or hung";
const SHUTDOWN: &str = "The computer was shut down or started again";

/// The last lines of the boot before.
fn of_linux(said: &str) -> Option<&'static str> {
    let has = |words: &[&str]| words.iter().any(|word| said.contains(word));
    if has(&["critical temperature reached"]) {
        return Some("The computer was too hot and switched itself off");
    }
    if has(&[
        "Reached target System Power Off",
        "Reached target System Reboot",
        "Shutting down.",
    ]) {
        return Some(SHUTDOWN);
    }
    if has(&[
        "Suspending system",
        "Performing sleep operation",
        "PM: suspend entry",
    ]) {
        return Some("The computer slept and did not wake up: probably its battery was empty");
    }
    (!said.trim().is_empty()).then_some(POWER)
}

/// Less than 0 is a fault of the hardware, 3 the button held down, 5 a normal end.
fn of_macos(said: &str) -> Option<&'static str> {
    let (_, code) = said.rsplit_once("Previous shutdown cause:")?;
    let code: i32 = code.split_whitespace().next()?.parse().ok()?;
    Some(match code {
        5 => SHUTDOWN,
        0 => POWER,
        3 => "Somebody held the power button of the computer",
        _ => "The computer switched itself off: probably its hardware or its heat",
    })
}

fn of_windows(said: &str) -> Option<&'static str> {
    let has = |id: &str| said.contains(&format!(">{id}</EventID>"));
    if has("1074") {
        return Some(SHUTDOWN);
    }
    (has("41") || has("6008")).then_some(POWER)
}

async fn say(program: &str, arguments: &[&str]) -> Option<String> {
    let mut command = Command::new(program);
    command
        .args(arguments)
        .stdin(Stdio::null())
        .kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(0x0800_0000);
    let output = timeout(PATIENCE, command.output()).await.ok()?.ok()?;
    Some(String::from_utf8_lossy(&output.stdout).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_system_says_about_its_end_is_understood() {
        assert_eq!(
            of_linux("x\nReached target System Power Off.\n"),
            Some(SHUTDOWN)
        );
        assert_eq!(of_linux("a usual line"), Some(POWER));
        assert_eq!(of_linux(""), None);
        assert!(
            of_linux("PM: suspend entry (deep)")
                .unwrap()
                .contains("slept")
        );
        let mac = |code: i32| format!("kernel: Previous shutdown cause: {code}\n");
        assert_eq!(of_macos(&mac(5)), Some(SHUTDOWN));
        assert_eq!(of_macos(&mac(0)), Some(POWER));
        assert!(of_macos(&mac(-128)).unwrap().contains("hardware"));
        assert_eq!(of_macos("nothing"), None);
        let windows = |id: u32| format!("<EventID Qualifiers='0'>{id}</EventID>");
        assert_eq!(of_windows(&windows(41)), Some(POWER));
        assert_eq!(of_windows(&windows(1074)), Some(SHUTDOWN));
    }

    #[test]
    fn only_murmur_itself_counts_as_ended_for_memory() {
        let line = |name: &str| format!("Out of memory: Killed process 12 ({name}) total-vm:1kB");
        assert!(is_ended_for_memory(&line("murmur")));
        assert!(!is_ended_for_memory(&line("firefox")));
    }

    #[test]
    fn the_place_of_a_failure_is_read_once_and_has_no_folder_of_a_person() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join(FAILED);
        std::fs::write(&file, "/home/ann/x/crates/murmur-net/src/a.rs:5").unwrap();
        let found = failed_at(folder.path());
        assert_eq!(found.as_deref(), Some("crates/murmur-net/src/a.rs:5"));
        assert_eq!(failed_at(folder.path()), None);
    }
}
