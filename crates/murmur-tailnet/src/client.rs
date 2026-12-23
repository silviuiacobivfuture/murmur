//! Runs the local `tailscale` command.

use std::{io, path::PathBuf, process::Stdio, time::Duration};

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
        let mut command = Command::new(&self.program);
        command
            .args(["status", "--json"])
            .stdin(Stdio::null())
            .kill_on_drop(true);
        let output = timeout(TIMEOUT, command.output())
            .await
            .map_err(|_| TailnetError::TimedOut)?
            .map_err(|error| match error.kind() {
                io::ErrorKind::NotFound => TailnetError::NotInstalled,
                _ => TailnetError::ServiceDown(error.to_string()),
            })?;
        // A stopped client can exit non-zero and still print a usable status.
        if output.stdout.is_empty() {
            let detail = String::from_utf8_lossy(&output.stderr);
            return Err(TailnetError::ServiceDown(detail.trim().to_owned()));
        }
        Status::parse(&output.stdout)
    }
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
