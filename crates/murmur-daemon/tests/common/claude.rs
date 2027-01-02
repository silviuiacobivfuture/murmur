//! A stand-in for Claude Code and systemd that only notes how it was called.
//! The tests do themselves what its hooks would do.

use std::{
    ffi::OsString, fs, os::unix::fs::PermissionsExt, path::PathBuf, sync::Arc, time::Duration,
};

use murmur_client::{Client, ClientError};
use murmur_daemon::{Starter, Timing};
use murmur_proto::{AgentStatus, Leading, Reply, Request, Secret, Start, Status};
use tokio::time::timeout;

use super::{Machine, PATIENCE, pair};
pub use super::{asking::turn, pages::role_facts};

pub const PIN: &str = "4071";
/// The session that the stand-in starts, and its short ID.
pub const NEW: &str = "1a2b3c4d-11c1-5252-8f83-b44272c89a39";
pub const SHORT: &str = "1a2b3c4d";

/// Files next to it tell it what to do.
const CLAUDE: &str = r#"#!/bin/sh
here=$(dirname "$0")
echo "$*" >> "$here/log"
case "$1" in
  auth) [ ! -e "$here/logged-out" ] ;;
  agents) cat "$here/sessions" ;;
  stop) ;;
  --version)
    if [ -e "$here/version" ]; then cat "$here/version"; else echo "2.1.358 (Claude Code)"; fi ;;
  mcp)
    if [ -n "$CLAUDECODE" ] && [ "$4" = - ]; then
      echo "Reading the JSON from stdin is refused inside a Claude Code session" >&2; exit 1
    fi
    echo "$CLAUDECODE" > "$here/around"
    pwd > "$here/folder"
    if [ "$2" = add-json ]; then
      cat >> "$here/servers"
      echo >> "$here/servers"
      if [ -e "$here/refuses" ]; then cat "$here/refuses" >&2; rm "$here/refuses"; exit 1; fi
    fi ;;
  -p)
    cat > "$here/asked"
    pwd > "$here/folder"
    if [ -e "$here/slow" ]; then echo x >> "$here/began"; exec sleep 30; fi
    if [ -e "$here/broken" ]; then echo "no space left" >&2; exit 1; fi
    cat "$here/choice" ;;
  *)
    if [ -e "$here/untrusted" ]; then echo "Error: Workspace not trusted." >&2; exit 1; fi
    if [ -e "$here/broken" ]; then echo "no space left" >&2; exit 1; fi
    pwd > "$here/folder"
    env > "$here/env"
    printf %s "$MURMUR_START" > "$here/key.new"
    mv "$here/key.new" "$here/key"
    if [ -e "$here/sessions.next" ]; then mv "$here/sessions.next" "$here/sessions"; fi
    echo "backgrounded · $(cat "$here/id")" ;;
esac
"#;
const SYSTEMD_RUN: &str = r#"#!/bin/sh
here=$(dirname "$0")
echo "$*" >> "$here/scopes"
while [ "$1" != "--" ]; do shift; done
shift
exec "$@"
"#;

pub struct Claude {
    pub folder: PathBuf,
}

impl Claude {
    /// Lets a machine start Claudes from now on.
    pub async fn install(machine: &mut Machine, timing: Timing) -> Self {
        Self::install_around(machine, timing, Vec::new()).await
    }

    /// The same, with what of a Claude is around the daemon.
    pub async fn install_around(
        machine: &mut Machine,
        timing: Timing,
        around: Vec<(&'static str, OsString)>,
    ) -> Self {
        let folder = machine.folder.path().join("bin");
        fs::create_dir_all(&folder).unwrap();
        for (name, content) in [("claude", CLAUDE), ("systemd-run", SYSTEMD_RUN)] {
            fs::write(folder.join(name), content).unwrap();
            fs::set_permissions(folder.join(name), fs::Permissions::from_mode(0o755)).unwrap();
        }
        let this = Self { folder };
        this.set("id", SHORT);
        this.set("sessions", "[]");
        this.set("log", "");
        let (program, plugin) = (this.folder.join("claude"), this.folder.join("no-plugin"));
        let trusted = machine.folder.path().to_owned();
        let recent = trusted.join("code");
        machine.stop().await;
        machine.timing = timing;
        machine.starter = Some(Starter {
            find: Arc::new(move || program.is_file().then(|| program.clone())),
            has_plugin: Arc::new(move || !plugin.exists()),
            trusted: Arc::new(move || vec![trusted.clone()]),
            recent: Arc::new(move || vec![recent.clone()]),
            around,
            home: Some(machine.folder.path().to_owned()),
            murmur: "/opt/murmur".into(),
            background: true,
            systemd_run: Some(this.folder.join("systemd-run")),
        });
        machine.resume().await;
        this
    }

    pub fn set(&self, name: &str, content: &str) {
        fs::write(self.folder.join(name), content).unwrap();
    }

    pub fn unset(&self, name: &str) {
        fs::remove_file(self.folder.join(name)).unwrap();
    }

    pub fn read(&self, name: &str) -> String {
        fs::read_to_string(self.folder.join(name)).unwrap_or_default()
    }

    /// Calls that begin like this.
    pub fn calls(&self, start: &str) -> Vec<String> {
        let log = self.read("log");
        let calls = log.lines().filter(|line| line.starts_with(start));
        calls.map(Into::into).collect()
    }

    pub async fn until_called(&self, start: &str, count: usize) {
        let wait = async {
            while self.calls(start).len() < count {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        };
        let called = timeout(PATIENCE, wait).await;
        assert!(called.is_ok(), "no {start:?} in {}", self.read("log"));
    }

    /// The key that a new Claude would find in its environment.
    pub async fn key(&self) -> String {
        self.until_called("--bg", 1).await;
        while self.read("key").is_empty() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let key = self.read("key");
        self.unset("key");
        key
    }

    /// What its list says about the new one.
    pub fn is_running(&self, is_running: bool) {
        let pid = if is_running { r#""pid":7,"# } else { "" };
        let one = format!(r#"[{{{pid}"id":"{SHORT}","sessionId":"{NEW}","status":"idle"}}]"#);
        self.set("sessions", &one);
    }
}

pub fn quick() -> Timing {
    Timing {
        look: Duration::from_millis(200),
        missing: Duration::from_millis(400),
        start_silent: Duration::from_secs(4),
        permission: Duration::from_secs(2),
        ..Timing::default()
    }
}

/// As the Human, who knows the PIN.
pub async fn human(machine: &Machine, request: Request) -> Result<Reply, ClientError> {
    let unlock = Request::Unlock {
        pin: Secret(PIN.into()),
    };
    let done = machine.ask_once(&[&unlock, &request]).await;
    match done {
        // What cannot be undone wants more than the PIN.
        Err(ClientError::Refused(refused)) if refused.code == "login.password" => {
            machine.ask(request).await
        }
        done => done,
    }
}

pub async fn human_code(machine: &Machine, request: Request) -> String {
    let refused = human(machine, request).await;
    refused.unwrap_err().failure().code
}

pub fn offline(session: &str) -> Request {
    Request::AgentOffline {
        claude_session: session.into(),
    }
}

/// As the hook of a new Claude that shows what it gets.
pub async fn report(machine: &Machine, session: &str, key: &str) -> String {
    let (text, mut client) = fetch(machine, session, key).await;
    client.received().await;
    // Answered only after the daemon took note of that.
    client.request(&Request::Status).await.unwrap();
    text
}

/// As one that did not show it yet, and may never do so.
pub async fn fetch(machine: &Machine, session: &str, key: &str) -> (String, Client) {
    let request = Request::Handover {
        claude_session: session.into(),
        key: key.into(),
    };
    let mut client = machine.client().await;
    match client.take(&request).await {
        Ok(Reply::Handover { text, .. }) => (text, client),
        other => panic!("unexpected {other:?}"),
    }
}

pub fn is_away(status: &Status) -> bool {
    matches!(status.roles.leading, Leading::Away { .. })
}

pub fn failed(code: &str) -> impl Fn(&Status) -> bool {
    move |status| {
        matches!(&status.roles.leading, Leading::Away { failure: Some(failure), .. }
            if failure.code == code)
    }
}

pub fn status_of(status: &Status, agent: &str) -> Option<AgentStatus> {
    let all = status.machines.iter().flat_map(|machine| &machine.agents);
    let mut all = all.filter(|one| one.name.as_str() == agent);
    all.next().map(|agent| agent.status)
}

pub fn is_starting(status: &Status, name: &str) -> bool {
    let start = role_facts(status, name).and_then(|facts| facts.start);
    matches!(start, Some(Start::Running(_)))
}

/// As `quick`, and somebody follows a lead that is gone after a moment.
pub fn follows() -> Timing {
    Timing {
        lead_takes: Duration::from_millis(500),
        lead_settles: Duration::from_millis(200),
        ..quick()
    }
}

/// `alpha`, whose agent `one` leads, and `beta`, which can and may start a Claude. There is
/// a PIN.
pub async fn may_follow(timing: Timing) -> (Machine, Machine, Claude) {
    let (mut a, mut b) = pair().await;
    let claude = Claude::install(&mut b, timing.clone()).await;
    a.stop().await;
    a.timing = timing;
    a.resume().await;
    a.enable("sa", "one").await;
    let set = Request::SetPin {
        current: None,
        new: Some(Secret(PIN.into())),
        password: super::password(),
    };
    a.ask(set).await.unwrap();
    b.until("the PIN", |s| s.pin_set && s.lead.is_some()).await;
    human(&b, Request::AllowStart { allowed: true })
        .await
        .unwrap();
    a.until("permission to start", |s| {
        role_facts(s, "beta").is_some_and(|facts| facts.start_allowed && !facts.folders.is_empty())
    })
    .await;
    (a, b, claude)
}

/// As `may_follow`, but `one` is gone, and nobody follows it for a long time.
pub async fn leaderless() -> (Machine, Machine, Claude) {
    let (a, b, claude) = may_follow(quick()).await;
    a.ask(offline("sa")).await.unwrap();
    for machine in [&a, &b] {
        machine.until("nobody leads", is_away).await;
    }
    (a, b, claude)
}

/// As `leaderless`, but murmur started a new one, which leads.
pub async fn led() -> (Machine, Machine, Claude) {
    let (a, b, claude) = may_follow(follows()).await;
    a.ask(offline("sa")).await.unwrap();
    let key = claude.key().await;
    claude.is_running(true);
    assert!(!report(&b, NEW, &key).await.is_empty());
    b.ask(turn(NEW, false)).await.unwrap();
    for machine in [&a, &b] {
        machine
            .until("a new one leads", |s| s.roles.leading == Leading::Here)
            .await;
    }
    (a, b, claude)
}

pub fn leads(name: &str) -> impl Fn(&Status) -> bool {
    move |status| {
        let lead = status.lead.as_ref().map(ToString::to_string);
        lead.as_deref() == Some(name) && status.roles.leading == Leading::Here
    }
}
