//! What a command needs to know about where it runs.

use std::{future::Future, path::PathBuf, process::ExitCode, time::Duration};

use murmur_client::{Client, instances::parent};
use murmur_proto::{Reply, Request, START_KEY, Status};

use crate::AgentError;

/// The environment variable by which `murmur claude` is known to the hooks.
pub const LAUNCHER: &str = "MURMUR_LAUNCHER";

/// Which Claude instance started this process, and how to reach the daemon.
#[derive(Debug, Clone)]
pub struct Context {
    pub socket: PathBuf,
    /// From the environment. Hooks use the ID in their input instead.
    pub claude_session: Option<String>,
    /// The process ID of Claude Code.
    pub claude_pid: Option<u32>,
    /// The folder the Claude instance works in.
    pub folder: PathBuf,
    /// Set if `murmur claude` started the Claude instance.
    pub launcher: Option<String>,
    /// Set if the daemon started the Claude instance as a lead.
    pub start_key: Option<String>,
    /// Whether Claude has a terminal, also one in the background. Without one, as
    /// with `claude -p` or in an editor, it takes no prompt before every hook of
    /// its start has ended, also those that run in the background.
    pub has_terminal: bool,
}

impl Context {
    pub fn from_env(socket: PathBuf) -> Self {
        let text = |name| std::env::var(name).ok().filter(|value| !value.is_empty());
        Self {
            socket,
            claude_session: text("CLAUDE_CODE_SESSION_ID"),
            // Claude Code sets CLAUDE_PID for hooks and shell commands, but not
            // for MCP servers, which it starts directly.
            claude_pid: text("CLAUDE_PID")
                .and_then(|pid| pid.parse().ok())
                .or_else(shell_or_claude),
            folder: std::env::var_os("CLAUDE_PROJECT_DIR")
                .filter(|folder| !folder.is_empty())
                .map(PathBuf::from)
                .or_else(|| std::env::current_dir().ok())
                .unwrap_or_default(),
            launcher: text(LAUNCHER),
            start_key: text(START_KEY),
            has_terminal: text("CLAUDE_CODE_ENTRYPOINT").as_deref() == Some("cli"),
        }
    }
}

/// What started this process, if an older Claude Code does not say who it is.
/// On Windows that can be a shell that ends right away, and the daemon would take
/// its Claude for closed.
fn shell_or_claude() -> Option<u32> {
    parent().filter(|_| cfg!(unix))
}

/// What a command prints, and its exit code.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Output {
    pub stdout: String,
    pub stderr: String,
    pub code: u8,
}

impl Output {
    pub fn emit(&self) -> ExitCode {
        use std::io::Write;
        // If nobody reads the output, there is nobody to tell about it.
        let _ = std::io::stdout().write_all(self.stdout.as_bytes());
        let _ = std::io::stderr().write_all(self.stderr.as_bytes());
        ExitCode::from(self.code)
    }
}

/// What a hook prints, and the messages in it, or the summary for a new lead. They
/// count as handed over only once it is printed. Until then a hook can end in many
/// ways, for example because the Human interrupts Claude, and they must come again.
#[derive(Default)]
#[must_use = "messages that are not confirmed are shown again"]
pub struct Answer {
    pub output: Output,
    unconfirmed: Option<Client>,
}

impl Answer {
    pub(crate) fn with_messages(output: Output, client: Client) -> Self {
        Self {
            output,
            unconfirmed: Some(client),
        }
    }

    /// Call it right after printing. The less time until the end, the better.
    pub async fn printed(self) {
        if let Some(mut client) = self.unconfirmed {
            client.received().await;
        }
    }
}

impl From<Output> for Answer {
    fn from(output: Output) -> Self {
        Self {
            output,
            unconfirmed: None,
        }
    }
}

/// Runs a request to the daemon that must not hang.
pub(crate) async fn within<T>(
    limit: Duration,
    work: impl Future<Output = Result<T, AgentError>>,
) -> Result<T, AgentError> {
    tokio::time::timeout(limit, work)
        .await
        .unwrap_or(Err(AgentError::Timeout))
}

pub(crate) async fn status(client: &mut Client) -> Result<Status, AgentError> {
    match client.request(&Request::Status).await? {
        Reply::Status(status) => Ok(status),
        _ => Err(AgentError::UnexpectedReply),
    }
}
