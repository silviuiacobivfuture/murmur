//! Runs the local `tailscale` command.

use std::{
    io,
    path::PathBuf,
    process::{Output, Stdio},
    time::Duration,
};

use tokio::{process::Command, time::timeout};

use crate::{Status, TailnetError};

const TIMEOUT: Duration = Duration::from_secs(5);
const MACOS_APP: &str = "/Applications/Tailscale.app/Contents/MacOS/Tailscale";

#[derive(Debug, Clone)]
pub struct Client {
    program: PathBuf,
}

impl Default for Client {
    fn default() -> Self {
        // The macOS app does not put its command on PATH.
        let app = PathBuf::from(MACOS_APP);
        let program = if cfg!(target_os = "macos") && app.exists() {
            app
        } else {
            "tailscale".into()
        };
        Self { program }
    }
}

impl Client {
    pub fn with_program(program: impl Into<PathBuf>) -> Self {
        Self {
            program: program.into(),
        }
    }

    pub async fn status(&self) -> Result<Status, TailnetError> {
        let output = self.run(&["status", "--json"], TIMEOUT).await?;
        // A stopped client can exit non-zero and still print a usable status.
        if output.stdout.is_empty() {
            return Err(TailnetError::ServiceDown(text(&output.stderr)));
        }
        Status::parse(&output.stdout)
    }

    pub(crate) async fn run(&self, args: &[&str], limit: Duration) -> Result<Output, TailnetError> {
        let mut command = Command::new(&self.program);
        command.args(args).stdin(Stdio::null()).kill_on_drop(true);
        timeout(limit, command.output())
            .await
            .map_err(|_| TailnetError::TimedOut)?
            .map_err(|error| not_started(&error))
    }

    /// As `run`, and fails if the command does.
    pub(crate) async fn must(&self, args: &[&str]) -> Result<Vec<u8>, TailnetError> {
        let output = self.run(args, TIMEOUT).await?;
        if output.status.success() {
            Ok(output.stdout)
        } else {
            Err(refusal(&output).unwrap_or_else(|| TailnetError::ServiceDown(reason(&output))))
        }
    }
}

fn not_started(error: &io::Error) -> TailnetError {
    match error.kind() {
        io::ErrorKind::NotFound => TailnetError::NotInstalled,
        _ => TailnetError::ServiceDown(error.to_string()),
    }
}

/// Failures that every command of the client can have, by their wording: the
/// exit code is the same for all.
pub(crate) fn refusal(output: &Output) -> Option<TailnetError> {
    let said = reason(output);
    let lower = said.to_lowercase();
    let has = |part: &str| lower.contains(part);
    if has("access denied") {
        Some(TailnetError::Denied(said))
    } else if has("flag provided but not defined") || has("unknown subcommand") {
        Some(TailnetError::TooOld(said))
    } else if has("failed to connect to local tailscale") {
        Some(TailnetError::ServiceDown(said))
    } else {
        None
    }
}

/// The first line that says something, from the error output if it has one.
pub(crate) fn reason(output: &Output) -> String {
    let (err, out) = (text(&output.stderr), text(&output.stdout));
    let mut lines = err.lines().chain(out.lines()).map(str::trim);
    lines
        .find(|line| !line.is_empty())
        .unwrap_or("it gave no reason")
        .to_owned()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn missing_program_is_reported_as_not_installed() {
        let client = Client::with_program("murmur-no-such-program");
        assert_eq!(
            client.status().await.unwrap_err(),
            TailnetError::NotInstalled
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn silent_failure_is_reported_as_service_down() {
        let client = Client::with_program("false");
        assert!(matches!(
            client.status().await,
            Err(TailnetError::ServiceDown(_))
        ));
    }
}
