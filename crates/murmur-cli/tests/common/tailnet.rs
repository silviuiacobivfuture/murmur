//! A made-up Tailscale client that can be signed in to networks, and `sudo`. What a person
//! does to it happens while murmur waits.

use std::{
    fs, io,
    path::{Path, PathBuf},
    time::Duration,
};

use murmur_cli::Ran;

use super::{CONNECTED, World, healthy, ran, script};

/// How the client begins.
#[derive(Clone, Copy)]
pub enum Start {
    Missing,
    /// Its state, such as "NeedsLogin", or "down" if its service is off.
    State(&'static str),
}

const CLIENT: &str = r#"
echo "$*" >> calls
state=$(cat state)
case "$*" in
  "status --json")
    case $state in
      down) echo 'failed to connect to local tailscaled; it is not running' >&2; exit 1 ;;
      Running) cat connected ;;
      *) echo "{\"BackendState\":\"$state\"}" ;;
    esac ;;
  "debug prefs") echo "{\"ControlURL\":\"$(cat server)\"}" ;;
  "switch --list --json") echo '[{"id":"0ld1","selected":true},{"id":"c3d4"}]' ;;
  "switch "*) cp before server; echo Running > state; echo Success. ;;
  up) echo Running > state ;;
  login*)
    cp server before
    for part; do case $part in --login-server=*) echo "${part#*=}" > server ;; esac; done
    echo empty > state
    . ./login ;;
esac"#;

/// Prints an address, and is let in.
pub const ACCEPTED: &str = r#"
printf '\nTo authenticate, visit:\n\n\thttps://sign.example/a/123\n\n' >&2
echo Running > state"#;

impl World {
    /// `login` is what `tailscale login` does.
    pub fn network(&mut self, start: Start, login: &str) {
        let folder = self.folder.path();
        let put = |name: &str, text: &str| fs::write(folder.join(name), text).unwrap();
        put("connected", CONNECTED);
        put("server", "https://controlplane.tailscale.com");
        put("login", login);
        put("calls", "");
        let home = format!("cd '{}'", folder.display());
        script(&folder.join("prepared"), &format!("{home}{CLIENT}"));
        let sudo = format!(
            "(cd '{}'; echo \"sudo $*\" >> calls)\nexec \"$@\"",
            folder.display()
        );
        script(&folder.join("sudo"), &sudo);
        put(
            "state",
            if let Start::State(state) = start {
                state
            } else {
                "down"
            },
        );
        if matches!(start, Start::State(_)) {
            fs::rename(folder.join("prepared"), folder.join("client")).unwrap();
        }
        self.env.tailnet = murmur_tailnet::Client::with_program(folder.join("client"));
        self.env.sudo = folder.join("sudo");
    }

    /// Answers system commands: the server at `good` exists, and `installer`
    /// puts the client in place.
    pub fn internet(&mut self, good: &'static str, installer: &'static str) {
        let folder = self.folder.path().to_owned();
        self.system(move |line| answer(&folder, good, installer, line));
    }

    /// What the client was asked to change.
    pub fn calls(&self) -> Vec<String> {
        let calls = fs::read_to_string(self.folder.path().join("calls")).unwrap();
        let reads = |line: &&str| {
            line.contains("status") || line.contains("prefs") || line.contains("--list")
        };
        let calls = calls
            .lines()
            .filter(|line| !reads(line) && !line.starts_with("sudo "));
        calls.map(str::to_owned).collect()
    }

    /// What a person does a moment later, in another window.
    pub fn meanwhile(&self, act: impl FnOnce(PathBuf) + Send + 'static) {
        let folder = self.folder.path().to_owned();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            act(folder);
        });
    }

    pub fn log(&self) -> String {
        self.commands.lock().unwrap().join("\n")
    }

    pub fn shown(&self) -> String {
        self.out.text() + &self.err.text()
    }

    /// The states that setup left for the log.
    pub fn met(&self) -> Vec<String> {
        let text = fs::read_to_string(self.env.data.join(murmur_proto::SETUP_LOG));
        let text = text.unwrap_or_default();
        text.lines().map(str::to_owned).collect()
    }
}

fn answer(folder: &Path, good: &str, installer: &str, line: &str) -> io::Result<Ran> {
    if line == "id -u" {
        return ran(true, "1000\n");
    }
    if line == "id -un" {
        return ran(true, "ana\n");
    }
    if line.contains("/key?v=") {
        return if line.contains(&format!("{good}/key?v=")) {
            ran(true, r#"{"legacyPublicKey":"","publicKey":"mkey:00"}"#)
        } else if line.contains("other.example") {
            ran(true, "<html>welcome</html>")
        } else {
            let mut failed = ran(false, "")?;
            failed.stderr = "curl: (6) Could not resolve host: nowhere.example\n".into();
            Ok(failed)
        };
    }
    if !installer.is_empty() && line.starts_with(installer) {
        fs::rename(folder.join("prepared"), folder.join("client"))?;
    }
    if line.contains("enable --now tailscaled") || line == "open -a Tailscale" {
        fs::write(folder.join("state"), "NeedsLogin")?;
    }
    if line.starts_with("pkgutil") {
        return ran(
            true,
            "1. Developer ID Installer: Tailscale Inc. (W5364U7YZB)\n",
        );
    }
    healthy(line)
}
