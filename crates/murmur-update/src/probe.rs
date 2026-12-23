//! Asks a program for its version.

use std::{
    io::{ErrorKind, Read},
    path::Path,
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use semver::Version;

const PATIENCE: Duration = Duration::from_secs(20);

fn start(program: &Path) -> std::io::Result<Child> {
    let mut tries = 0;
    loop {
        let result = Command::new(program)
            .arg("--version")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn();
        match result {
            // Another thread that is starting a process holds the new file open
            // for a moment.
            Err(error) if error.kind() == ErrorKind::ExecutableFileBusy && tries < 50 => {
                tries += 1;
                thread::sleep(Duration::from_millis(20));
            }
            other => return other,
        }
    }
}

pub(crate) fn version_of(program: &Path) -> Result<Version, String> {
    let mut child = start(program).map_err(|error| format!("it did not start: {error}"))?;
    let deadline = Instant::now() + PATIENCE;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(10)),
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("it did not report its version in time".into());
            }
            Err(error) => return Err(error.to_string()),
        }
    };
    if !status.success() {
        return Err(format!("it stopped with {status}"));
    }
    let mut buffer = [0; 256];
    let count = child
        .stdout
        .take()
        .and_then(|mut output| output.read(&mut buffer).ok())
        .unwrap_or_default();
    let text = String::from_utf8_lossy(buffer.get(..count).unwrap_or_default()).into_owned();
    text.split_whitespace()
        .find_map(|word| Version::parse(word).ok())
        .ok_or_else(|| "it did not report a version".into())
}
