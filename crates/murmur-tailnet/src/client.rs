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

#[derive(Debug, Clone, Default)]
pub struct Client {
    /// `None` looks for it each time, so one installed meanwhile is found.
    program: Option<PathBuf>,
    /// Runs the client with more rights, as `sudo` does.
    through: Option<PathBuf>,
}

impl Client {
    pub fn with_program(program: impl Into<PathBuf>) -> Self {
        Self {
            program: Some(program.into()),
            through: None,
        }
    }

    /// The same client, started by `helper`, such as `sudo`.
    pub fn through(&self, helper: impl Into<PathBuf>) -> Self {
        Self {
            program: self.program.clone(),
            through: Some(helper.into()),
        }
    }

    pub fn program(&self) -> PathBuf {
        self.program.clone().unwrap_or_else(find)
    }

    /// The same as text, for a command that a person reads.
    pub fn program_name(&self) -> String {
        self.program().to_string_lossy().into_owned()
    }

    pub(crate) fn command(&self, args: &[&str]) -> Command {
        let mut command = match &self.through {
            Some(helper) => {
                let mut command = Command::new(helper);
                command.arg(self.program());
                command
            }
            None => Command::new(self.program()),
        };
        // The macOS app guesses from the terminal's variables whether to be a
        // window or a command. A background service has none of them.
        command.env("TAILSCALE_BE_CLI", "1");
        command.args(args).stdin(Stdio::null()).kill_on_drop(true);
        command
    }

    pub(crate) fn not_started(&self, error: &io::Error) -> TailnetError {
        match (error.kind(), &self.through) {
            (io::ErrorKind::NotFound, None) => TailnetError::NotInstalled,
            (io::ErrorKind::NotFound, Some(helper)) => {
                TailnetError::Denied(format!("the `{}` command was not found", helper.display()))
            }
            _ => TailnetError::ServiceDown(error.to_string()),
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

    /// The name of the active network, which every account may ask for.
    pub async fn tailnet(&self) -> Result<String, TailnetError> {
        let json = self.must(&["status", "--json"]).await?;
        let status: serde_json::Value = serde_json::from_slice(&json)
            .map_err(|error| TailnetError::Unreadable(error.to_string()))?;
        let name = status["CurrentTailnet"]["Name"].as_str();
        name.map(str::to_owned)
            .ok_or_else(|| TailnetError::Unreadable("its status names no network".into()))
    }

    pub(crate) async fn run(&self, args: &[&str], limit: Duration) -> Result<Output, TailnetError> {
        timeout(limit, self.command(args).output())
            .await
            .map_err(|_| TailnetError::TimedOut)?
            .map_err(|error| self.not_started(&error))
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

/// The apps for macOS and Windows do not always put their command on PATH, and
/// a terminal that was open during the installation does not see it.
fn find() -> PathBuf {
    let places: Vec<PathBuf> = if cfg!(target_os = "macos") {
        vec![
            "/Applications/Tailscale.app/Contents/MacOS/Tailscale".into(),
            "/usr/local/bin/tailscale".into(),
            "/opt/homebrew/bin/tailscale".into(),
        ]
    } else if cfg!(windows) {
        let folder = std::env::var_os("ProgramFiles").map(PathBuf::from);
        let program = folder.map(|folder| folder.join("Tailscale").join("tailscale.exe"));
        program.into_iter().collect()
    } else {
        Vec::new()
    };
    let found = places.into_iter().find(|path| path.exists());
    found.unwrap_or_else(|| "tailscale".into())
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
    async fn the_mac_app_is_told_to_be_a_command() {
        let app = r#"[ "$TAILSCALE_BE_CLI" = 1 ] || { echo "The window opens"; exit 0; }
echo '{"BackendState":"Running","CurrentTailnet":{"Name":"home.example"}}'"#;
        let name = crate::stand_in::with(app, async |client| client.tailnet().await).await;
        assert_eq!(name.unwrap(), "home.example");
    }

    #[tokio::test]
    async fn a_missing_helper_is_not_a_missing_client() {
        let client = Client::with_program("tailscale").through("murmur-no-such-program");
        assert!(matches!(
            client.status().await,
            Err(TailnetError::Denied(why)) if why.contains("murmur-no-such-program")
        ));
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
