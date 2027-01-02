//! A made-up Tailscale client. What a person does to it happens while murmur waits.

use std::{fs, path::PathBuf, time::Duration};

use super::{CONNECTED, World, script};

/// How the client begins.
pub enum Start {
    Missing,
    /// Its state, such as "NeedsLogin", or "down" if its service is off.
    State(&'static str),
}

/// It writes down what it was asked, and does nothing else.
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
esac"#;

impl World {
    pub fn network(&mut self, start: Start) {
        let folder = self.folder.path();
        let put = |name: &str, text: &str| fs::write(folder.join(name), text).unwrap();
        put("connected", CONNECTED);
        put("server", "https://controlplane.tailscale.com");
        put("calls", "");
        let home = format!("cd '{}'", folder.display());
        script(&folder.join("prepared"), &format!("{home}{CLIENT}"));
        put(
            "state",
            match start {
                Start::State(state) => state,
                Start::Missing => "Running",
            },
        );
        if matches!(start, Start::State(_)) {
            fs::rename(folder.join("prepared"), folder.join("client")).unwrap();
        }
        self.env.tailnet = murmur_tailnet::Client::with_program(folder.join("client"));
    }

    /// What a person does a moment later, in another window.
    pub fn meanwhile(&self, act: impl FnOnce(PathBuf) + Send + 'static) {
        let folder = self.folder.path().to_owned();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            act(folder);
        });
    }

    /// What the client was asked to change, which murmur never does.
    pub fn calls(&self) -> Vec<String> {
        let calls = fs::read_to_string(self.folder.path().join("calls")).unwrap();
        let reads = |line: &&str| ["status --json", "debug prefs"].contains(line);
        let calls = calls.lines().filter(|line| !reads(line));
        calls.map(str::to_owned).collect()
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
