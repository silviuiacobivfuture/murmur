//! The networks that the client is logged in to, called profiles. One of them
//! is active at a time.

use std::time::Duration;

use serde::Deserialize;

use crate::{
    Client, TailnetError,
    client::{reason, refusal},
};

/// The control server of Tailscale itself.
pub const TAILSCALE_SERVER: &str = "https://controlplane.tailscale.com";
/// An older name of the same server, which the client treats as equal.
const OLD_SERVER: &str = "https://login.tailscale.com";
/// The client waits until the other network is connected.
const SWITCH: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Profile {
    pub id: String,
    /// The name given to `tailscale login --nickname`, or else the account.
    #[serde(default)]
    pub nickname: String,
    #[serde(default)]
    pub tailnet: String,
    #[serde(default)]
    pub account: String,
    #[serde(default)]
    pub selected: bool,
}

#[derive(Deserialize)]
struct Prefs {
    #[serde(rename = "ControlURL")]
    control_url: String,
}

impl Client {
    /// Every network the client is logged in to. On Linux only root and the
    /// operator may ask, and others get `Denied`.
    pub async fn profiles(&self) -> Result<Vec<Profile>, TailnetError> {
        let json = self.must(&["switch", "--list", "--json"]).await?;
        serde_json::from_slice(&json).map_err(|error| TailnetError::Unreadable(error.to_string()))
    }

    /// Changes to another network, by its profile's ID. `NotConnected` means
    /// that it did change, but that the other network is logged out or off.
    pub async fn switch(&self, id: &str) -> Result<(), TailnetError> {
        // Names also work, but one could look like an option.
        if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric()) {
            return Err(TailnetError::SwitchFailed(format!(
                "{id:?} is not the ID of a profile"
            )));
        }
        let output = self.run(&["switch", id], SWITCH).await?;
        let said = String::from_utf8_lossy(&output.stdout);
        if said.contains("Logged out.") {
            return Err(TailnetError::NotConnected("NeedsLogin".into()));
        }
        if output.status.success() {
            return Ok(());
        }
        if said.contains("Tailscale is stopped") {
            return Err(TailnetError::NotConnected("Stopped".into()));
        }
        Err(refusal(&output).unwrap_or_else(|| TailnetError::SwitchFailed(reason(&output))))
    }

    /// The control server of the active network, in the form of
    /// `server_address`. Every account may ask. The client has no stable
    /// command that says it, and `tailscale status` does not.
    pub async fn control_url(&self) -> Result<String, TailnetError> {
        let json = self.must(&["debug", "prefs"]).await?;
        // The error must not repeat the settings, which are private.
        let prefs: Prefs = serde_json::from_slice(&json)
            .map_err(|_| TailnetError::Unreadable("its settings name no server".into()))?;
        Ok(server_address(&prefs.control_url))
    }
}

/// One form for each server, so that addresses can be compared.
pub fn server_address(url: &str) -> String {
    match url.trim().trim_end_matches('/') {
        "" | OLD_SERVER => TAILSCALE_SERVER.into(),
        other => other.into(),
    }
}

#[cfg(unix)]
#[cfg(test)]
mod tests {
    use std::process::Command;

    use super::*;

    /// A stand-in for the client, which runs `body` with its arguments.
    async fn with<T>(body: &str, ask: impl AsyncFnOnce(Client) -> T) -> T {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("tailscale");
        // Written by another process: while this one has a file open for writing,
        // a program that another test starts would hold it open too.
        let write = r#"printf '#!/bin/sh\n%s\n' "$2" > "$1" && chmod 700 "$1""#;
        let wrote = Command::new("sh")
            .args(["-c", write, "sh"])
            .args([path.as_os_str(), body.as_ref()])
            .status();
        assert!(wrote.unwrap().success());
        ask(Client::with_program(path)).await
    }

    async fn profiles(body: &str) -> Result<Vec<Profile>, TailnetError> {
        with(body, async |client| client.profiles().await).await
    }

    #[tokio::test]
    async fn profiles_are_read_and_new_fields_ignored() {
        let list = r#"[ "$*" = "switch --list --json" ] && echo '[
            {"id":"a1b2","nickname":"work","tailnet":"example.com","account":"ana@example.com",
             "selected":true,"future":1},
            {"id":"c3d4","tailnet":"net.example"}]'"#;
        let found = profiles(list).await.unwrap();
        assert_eq!((found[0].id.as_str(), found[0].selected), ("a1b2", true));
        assert_eq!(found[0].account, "ana@example.com");
        assert_eq!(
            (found[1].tailnet.as_str(), found[1].selected),
            ("net.example", false)
        );
        assert_eq!(profiles("echo '[]'").await.unwrap(), []);
    }

    #[tokio::test]
    async fn refusals_are_told_apart() {
        let old = "echo 'flag provided but not defined: -json' >&2; echo USAGE; exit 2";
        assert!(matches!(profiles(old).await, Err(TailnetError::TooOld(_))));
        let denied = "echo 'Access denied: profiles access denied' >&2; exit 1";
        assert!(matches!(
            profiles(denied).await,
            Err(TailnetError::Denied(why)) if why.contains("profiles access denied")
        ));
        let down = "echo 'failed to connect to local tailscaled; not running?' >&2; exit 1";
        assert!(matches!(
            profiles(down).await,
            Err(TailnetError::ServiceDown(_))
        ));
        assert!(matches!(
            profiles("echo nonsense").await,
            Err(TailnetError::Unreadable(_))
        ));
    }

    #[tokio::test]
    async fn switching_reports_where_it_ended() {
        let to =
            async |body: &str, id: &str| with(body, async |client| client.switch(id).await).await;
        let works = r#"[ "$*" = "switch a1b2" ] && echo Success."#;
        assert_eq!(to(works, "a1b2").await, Ok(()));
        for bad in ["", "--list", "two words", "a\nb"] {
            assert!(matches!(
                to("exit 0", bad).await,
                Err(TailnetError::SwitchFailed(_))
            ));
        }
        let missing = "echo 'No profile named \"ffff\"' >&2; exit 1";
        assert_eq!(
            to(missing, "ffff").await,
            Err(TailnetError::SwitchFailed(
                "No profile named \"ffff\"".into()
            ))
        );
        assert_eq!(
            to("echo 'Logged out.'", "a1b2").await,
            Err(TailnetError::NotConnected("NeedsLogin".into()))
        );
        assert_eq!(
            to("echo 'Tailscale is stopped.'; exit 1", "a1b2").await,
            Err(TailnetError::NotConnected("Stopped".into()))
        );
    }

    #[tokio::test]
    async fn the_server_has_one_form_and_settings_stay_private() {
        let url = async |json: &str| {
            let body = format!("[ \"$*\" = 'debug prefs' ] && echo '{json}'");
            with(&body, async |client| client.control_url().await).await
        };
        let own = url(r#"{"ControlURL":"https://head.example/"}"#).await;
        assert_eq!(own.as_deref(), Ok("https://head.example"));
        for tailscale in ["", OLD_SERVER, TAILSCALE_SERVER] {
            let found = url(&format!(r#"{{"ControlURL":"{tailscale}"}}"#)).await;
            assert_eq!(found.as_deref(), Ok(TAILSCALE_SERVER));
        }
        let error = url(r#"{"ControlURL":5,"Config":"private"}"#).await;
        assert!(!format!("{error:?}").contains("private"));
    }
}
