//! Logs in to a network. A person must open an address in a browser, so this
//! takes minutes.

use std::{process::Stdio, time::Duration};

use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, BufReader},
    time::{Instant, interval_at, timeout_at},
};

use crate::{Client, TailnetError};

const REMIND: Duration = Duration::from_secs(30);
/// Bounds memory. The client prints a few lines.
const MAX_OUTPUT: u64 = 256 * 1024;

#[derive(Debug, Clone)]
pub struct Login {
    /// The address of the control server.
    pub server: String,
    /// The Linux account that may then control Tailscale without root.
    pub operator: Option<String>,
    pub limit: Duration,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Progress {
    /// The address at which a person signs in.
    Visit(String),
    /// The address at which an administrator lets this machine in.
    Approve(String),
    /// Nothing new since then.
    Waiting(Duration),
}

impl Login {
    /// What the client is told, so that a person can read it before.
    pub fn arguments(&self) -> Vec<String> {
        let mut arguments = vec![
            "login".into(),
            format!("--login-server={}", self.server),
            // It ends by itself, even if this program can no longer stop it.
            format!("--timeout={}s", self.limit.as_secs()),
        ];
        arguments.extend(
            self.operator
                .as_ref()
                .map(|name| format!("--operator={name}")),
        );
        arguments
    }
}

impl Client {
    /// Adds a network and makes it the active one. The client leaves the
    /// current one first, so after an error `switch` must bring that back. On
    /// Linux it needs root, even for the operator: that is a setting of each
    /// network, which a new one does not have yet.
    ///
    /// Dropping the future stops it.
    pub async fn login(
        &self,
        login: &Login,
        mut on: impl FnMut(Progress),
    ) -> Result<(), TailnetError> {
        let arguments = login.arguments();
        let args: Vec<_> = arguments.iter().map(String::as_str).collect();
        let started = Instant::now();
        let deadline = started + login.limit + Duration::from_secs(5);
        let mut child = self
            .command(&args)
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| self.not_started(&error))?;
        let mut said = Said::default();
        if let Some(output) = child.stderr.take() {
            let mut lines = BufReader::new(output.take(MAX_OUTPUT)).lines();
            let mut remind = interval_at(started + REMIND, REMIND);
            loop {
                tokio::select! {
                    line = timeout_at(deadline, lines.next_line()) => match line {
                        Err(_) => return Err(TailnetError::LoginTimedOut),
                        Ok(Ok(Some(line))) => {
                            if let Some(step) = said.read(&line) {
                                on(step);
                            }
                        }
                        Ok(_) => break,
                    },
                    _ = remind.tick() => on(Progress::Waiting(started.elapsed())),
                }
            }
        }
        let status = timeout_at(deadline, child.wait())
            .await
            .map_err(|_| TailnetError::LoginTimedOut)?
            .map_err(|error| TailnetError::LoginFailed(error.to_string()))?;
        if status.success() {
            Ok(())
        } else {
            Err(said.failure())
        }
    }
}

/// What the client has printed so far.
#[derive(Default)]
struct Said {
    approve: bool,
    /// Lines that are not part of the instructions, which may hold an error.
    other: Vec<String>,
}

impl Said {
    fn read(&mut self, line: &str) -> Option<Progress> {
        let line = line.trim();
        if line.starts_with("https://") || line.starts_with("http://") {
            return Some(if self.approve {
                Progress::Approve(line.into())
            } else {
                Progress::Visit(line.into())
            });
        }
        if line.starts_with("To authenticate") {
            self.approve = false;
        } else if line.starts_with("To approve") {
            self.approve = true;
        } else if !line.is_empty() {
            self.other.push(line.into());
        }
        None
    }

    fn failure(self) -> TailnetError {
        let all = self.other.join("\n").to_lowercase();
        // Ctrl+C can reach the client alone, when sudo gives it its own terminal.
        if all.contains("context canceled") {
            return TailnetError::LoginCancelled;
        }
        if all.contains("timeout waiting") {
            return TailnetError::LoginTimedOut;
        }
        // After a refusal, the client explains how to use sudo.
        let denied = |line: &&String| line.to_lowercase().contains("access denied");
        if let Some(line) = self.other.iter().find(denied) {
            return TailnetError::Denied(line.clone());
        }
        let last = self.other.last().cloned();
        TailnetError::LoginFailed(last.unwrap_or_else(|| "it gave no reason".into()))
    }
}

#[cfg(unix)]
#[cfg(test)]
mod tests {
    use super::*;
    use crate::stand_in::with;

    async fn login(body: &str, limit: u64) -> (Result<(), TailnetError>, Vec<Progress>) {
        let login = Login {
            server: "https://head.example".into(),
            operator: Some("ana".into()),
            limit: Duration::from_secs(limit),
        };
        let mut steps = Vec::new();
        let result = with(body, async |client| {
            client.login(&login, |step| steps.push(step)).await
        })
        .await;
        (result, steps)
    }

    #[tokio::test]
    async fn the_addresses_to_open_are_reported() {
        let body = r#"
            [ "$*" = "login --login-server=https://head.example --timeout=60s --operator=ana" ] || exit 9
            printf '\nTo authenticate, visit:\n\n\thttps://head.example/register/abc\n\n' >&2
            printf '\nTo approve your machine, visit (as admin):\n\n\thttps://head.example/admin\n\n' >&2
            echo Success. >&2"#;
        let (result, steps) = login(body, 60).await;
        assert_eq!(result, Ok(()));
        assert_eq!(
            steps,
            [
                Progress::Visit("https://head.example/register/abc".into()),
                Progress::Approve("https://head.example/admin".into()),
            ]
        );
    }

    #[tokio::test]
    async fn every_way_to_fail_is_named() {
        let fails = async |text: &str| {
            let body = format!("echo 'To authenticate, visit:' >&2; echo '{text}' >&2; exit 1");
            login(&body, 60).await.0.unwrap_err()
        };
        assert_eq!(
            fails("backend error: register request: node not allowed").await,
            TailnetError::LoginFailed("backend error: register request: node not allowed".into())
        );
        assert_eq!(
            fails("context canceled").await,
            TailnetError::LoginCancelled
        );
        assert_eq!(
            fails("timeout waiting for Tailscale service to enter a Running state").await,
            TailnetError::LoginTimedOut
        );
        assert!(matches!(
            fails("Access denied: profiles access denied").await,
            TailnetError::Denied(_)
        ));
        assert_eq!(
            login("exit 1", 60).await.0,
            Err(TailnetError::LoginFailed("it gave no reason".into()))
        );
    }

    #[tokio::test]
    async fn a_client_that_ignores_the_limit_is_stopped() {
        tokio::time::pause();
        let (result, steps) = login("exec sleep 1000", 40).await;
        assert_eq!(result, Err(TailnetError::LoginTimedOut));
        assert!(matches!(steps[..], [Progress::Waiting(time)] if time.as_secs() == 30));
    }
}
