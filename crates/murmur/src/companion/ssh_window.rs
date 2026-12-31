//! Opens a terminal window that connects to another machine. Finding the terminal of
//! this desktop is the smaller part of this file, for `terminal` to take over.
//!
//! The command line has the path of murmur, the ID of a room and the name of a
//! machine. None of them can hold a space or a quote.

use std::process::{Command, Stdio};

use murmur_core::Label;
use murmur_proto::{Failure, SshProblem};

pub(super) fn open(room: &str, machine: &Label) {
    let murmur = std::env::current_exe().unwrap_or_else(|_| "murmur".into());
    let murmur = murmur.to_string_lossy().into_owned();
    let mut line = vec![
        murmur,
        "ssh".into(),
        machine.to_string(),
        "--keep-open".into(),
    ];
    if !room.is_empty() {
        line.extend(["--room".into(), room.into()]);
    }
    if let Err(why) = in_terminal(&line) {
        super::show_problem(Failure::from(&SshProblem::Failed(why)));
    }
}

/// Runs a command in a new window of the terminal that `TERMINAL` names.
fn in_terminal(line: &[String]) -> Result<(), String> {
    let terminal = std::env::var_os("TERMINAL").filter(|name| !name.is_empty());
    let terminal = terminal.ok_or("murmur does not know which terminal to open")?;
    let started = Command::new(terminal)
        .arg("-e")
        .args(line)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    let mut process = started.map_err(|error| format!("the terminal did not open: {error}"))?;
    // Waiting for it keeps no finished process behind.
    std::thread::spawn(move || process.wait());
    Ok(())
}
