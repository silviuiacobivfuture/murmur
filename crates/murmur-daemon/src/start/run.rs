//! Runs a program such as Claude Code to its end, and says why it failed.

use std::{process::Stdio, time::Duration};

use serde::Deserialize;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    process::Command,
    time::timeout,
};

use super::claude::is_id;
use crate::{DaemonError, RoleError};

/// `claude` returns at once, but may install an update first.
const LIMIT: Duration = Duration::from_secs(45);
/// What a program that ended may still have to say. Something it started can
/// hold the pipe open for good.
const DRAIN: Duration = Duration::from_millis(500);
const MAX_WHY: usize = 200;

#[derive(Deserialize)]
struct Failed {
    result: String,
}

/// Reads `backgrounded · 1a2b3c4d`, whatever is around it.
pub(super) fn started_id(said: &str) -> Option<String> {
    let (_, rest) = said.split_once("backgrounded")?;
    let line = rest.lines().next()?;
    let mut words = line.split(|c: char| !c.is_ascii_alphanumeric() && c != '-');
    words.find(|word| is_id(word)).map(Into::into)
}

/// Runs a command and returns what it said, or why it failed.
pub(super) async fn run(command: Command) -> Result<String, DaemonError> {
    run_with(command, Vec::new()).await
}

/// As `run`, for a program that reads `input`.
pub(crate) async fn run_with(command: Command, input: Vec<u8>) -> Result<String, DaemonError> {
    run_within(command, input, LIMIT).await
}

/// As `run_with`, for one that may take longer.
pub(crate) async fn run_within(
    mut command: Command,
    input: Vec<u8>,
    limit: Duration,
) -> Result<String, DaemonError> {
    if !input.is_empty() {
        command.stdin(Stdio::piped());
    }
    let failed = |why: &str| DaemonError::from(RoleError::ClaudeFailed(why.into()));
    let mut child = command.spawn().map_err(|e| failed(&e.to_string()))?;
    let (out, err) = (child.stdout.take(), child.stderr.take());
    if let Some(mut stdin) = child.stdin.take() {
        // One that ends without reading it says why in its own words.
        tokio::spawn(async move { stdin.write_all(&input).await });
    }
    let (mut said, mut complained) = (Vec::new(), Vec::new());
    let ended = {
        let read = async {
            if let (Some(mut out), Some(mut err)) = (out, err) {
                let _ = tokio::join!(out.read_to_end(&mut said), err.read_to_end(&mut complained));
            }
        };
        tokio::pin!(read);
        let both = async {
            tokio::select! {
                () = &mut read => child.wait().await,
                ended = child.wait() => {
                    let _ = timeout(DRAIN, &mut read).await;
                    ended
                }
            }
        };
        timeout(limit, both).await
    };
    let status = match ended {
        Ok(status) => status.map_err(|e| failed(&e.to_string()))?,
        Err(_) => return Err(failed("it took too long")),
    };
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    if status.success() {
        return Ok(text(&said));
    }
    let (complained, said) = (text(&complained), text(&said));
    if [&complained, &said]
        .iter()
        .any(|text| text.contains("not trusted"))
    {
        return Err(RoleError::Untrusted.into());
    }
    // With `--output-format json` it says there why.
    let result = serde_json::from_str::<Failed>(&said).map(|failed| failed.result);
    let said = result.unwrap_or(said);
    let mut lines = complained.lines().chain(said.lines()).map(str::trim);
    let why = lines.find(|line| !line.is_empty());
    let why = why.unwrap_or("it gave no reason").chars();
    let why: String = why.filter(|c| !c.is_control()).take(MAX_WHY).collect();
    Err(failed(&why))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_id_is_found_in_what_claude_says() {
        for said in [
            "backgrounded · 1a2b3c4d",
            "Note: x\nbackgrounded · 1a2b3c4d · Lead\n  claude attach 1a2b3c4d\n",
            "\u{1b}[2mbackgrounded\u{1b}[0m · 1a2b3c4d\u{1b}[0m",
        ] {
            assert_eq!(started_id(said).as_deref(), Some("1a2b3c4d"), "{said:?}");
        }
        assert_eq!(started_id("backgrounded\n1a2b3c4d"), None);
        assert_eq!(started_id("started 1a2b3c4d"), None);
    }
}
