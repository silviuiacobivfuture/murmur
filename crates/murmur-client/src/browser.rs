//! Opens an address with the Human's own browser.

use std::{
    ffi::OsStr,
    io,
    process::{Command, Stdio},
};

/// Waits until the browser has it, which may take a moment.
pub fn open(link: &OsStr) -> io::Result<()> {
    // For tests, and for whoever prefers another browser.
    let chosen = std::env::var_os("MURMUR_BROWSER").filter(|chosen| !chosen.is_empty());
    let mut command = match &chosen {
        Some(chosen) => Command::new(chosen),
        None => opener(),
    };
    let done = command
        .arg(link)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()?;
    match done.success() {
        true => Ok(()),
        false => Err(io::Error::other(format!("it ended with {done}"))),
    }
}

/// None of them uses a shell.
fn opener() -> Command {
    if cfg!(target_os = "macos") {
        Command::new("/usr/bin/open")
    } else if cfg!(windows) {
        let mut command = Command::new("rundll32.exe");
        command.arg("url.dll,FileProtocolHandler");
        command
    } else {
        Command::new("xdg-open")
    }
}
