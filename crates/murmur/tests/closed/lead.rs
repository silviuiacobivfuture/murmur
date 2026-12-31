//! The hook of a new lead that is stopped somewhere between asking for its
//! summary and showing it. Without that, it would lead and know nothing.

use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::Path,
    process::Command,
    time::{Duration, Instant},
};

use murmur_client::Client;
use murmur_proto::{LoginAsk, OWN_PROMPT, Request, START_KEY, Secret};
use serde_json::json;

use super::{Desk, PATIENCE, Process, apart, claude, steps::stopped};

const PIN: &str = "4071";
/// How the summary begins that a hook shows.
const SUMMARY: &str = "What follows is what murmur knows of the work until now.";
const CLAUDE: &str = r#"#!/bin/sh
here=$(dirname "$0")
case "$1" in
  auth) ;;
  agents) cat "$here/sessions" ;;
  stop) ;;
  *)
    printf %s "$MURMUR_START" > "$here/key.new"
    mv "$here/key.new" "$here/key"
    echo "backgrounded · 1a2b3c4d" ;;
esac
"#;
const SYSTEMD_RUN: &str = r#"#!/bin/sh
while [ "$1" != "--" ]; do shift; done
shift
exec "$@"
"#;

/// A desk that may start a Claude. The programs in its folder stand in for
/// Claude Code and systemd.
async fn desk() -> Desk {
    let mut desk = Desk::new();
    let home = desk.folder.path().to_owned();
    for (name, content) in [("claude", CLAUDE), ("systemd-run", SYSTEMD_RUN)] {
        fs::write(home.join(name), content).unwrap();
        fs::set_permissions(home.join(name), fs::Permissions::from_mode(0o755)).unwrap();
    }
    fs::write(home.join("sessions"), "[]").unwrap();
    let plugins = home.join(".claude/plugins");
    fs::create_dir_all(&plugins).unwrap();
    let list = json!({"plugins": {"murmur@murmur": [{}]}}).to_string();
    fs::write(plugins.join("installed_plugins.json"), list).unwrap();
    desk.daemon = None;
    desk.start();
    let set = Request::SetPin {
        current: None,
        new: Some(Secret(PIN.into())),
        password: Some(Secret("correct horse battery".into())),
    };
    logged_in(&desk).await.request(&set).await.unwrap();
    human(&desk, Request::AllowStart { allowed: true }).await;
    desk
}

async fn logged_in(desk: &Desk) -> Client {
    let mut client = Client::connect(&desk.socket()).await.unwrap();
    let login = Request::Login(LoginAsk::In {
        password: Secret("correct horse battery".into()),
        once: true,
    });
    client.request(&login).await.unwrap();
    client
}

async fn human(desk: &Desk, request: Request) {
    let mut client = logged_in(desk).await;
    let pin = Secret(PIN.into());
    client.request(&Request::Unlock { pin }).await.unwrap();
    client.request(&request).await.unwrap();
}

async fn is_known(desk: &Desk, session: &str) -> bool {
    let mut client = Client::connect(&desk.socket()).await.unwrap();
    let claude_session = session.into();
    let found = client.request(&Request::FindAgent { claude_session }).await;
    found.is_ok()
}

/// Starts a new lead, and returns the key that shows that it is the one.
async fn begin(desk: &Desk) -> String {
    let start = Request::StartLead {
        machine: "desk".parse().unwrap(),
        folder: None,
    };
    human(desk, start).await;
    let key = desk.folder.path().join("key");
    let started = Instant::now();
    while !key.exists() {
        if started.elapsed() > PATIENCE {
            let mut client = Client::connect(&desk.socket()).await.unwrap();
            let status = client.request(&Request::Status).await;
            panic!("no Claude was started: {status:#?}");
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let found = fs::read_to_string(&key).unwrap();
    fs::remove_file(&key).unwrap();
    found
}

fn hook(desk: &Desk, claude: &Process, event: &str, key: Option<&str>) -> Command {
    let mut hook = desk.command_of(claude, &["hook", event]);
    if let Some(key) = key {
        hook.env(START_KEY, key);
    }
    hook
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_lead_gets_its_summary_wherever_its_hook_is_stopped() {
    if !apart::is_outside() {
        return;
    }
    if !Path::new("/run/systemd/system").is_dir() {
        // murmur starts none here.
        return;
    }
    let mut desk = desk().await;
    let claude = claude();
    for (arrives, event) in [
        (false, "handover"),
        (true, "handover"),
        (true, "user-prompt-submit"),
    ] {
        for at in 0.. {
            let round = format!("{event} {arrives} {at}");
            let session = format!("{}-{arrives}-{at}-0000", &event[..4]);
            let list = json!([{"id": "none", "sessionId": session, "pid": 7, "status": "idle"}]);
            fs::write(desk.folder.path().join("sessions"), list.to_string()).unwrap();
            let key = begin(&desk).await;
            let prompt = format!("{OWN_PROMPT} Go on.");
            let input = json!({"session_id": session, "prompt": prompt}).to_string();
            let first = hook(&desk, &claude, event, Some(&key));
            let (first, was_stopped) = stopped(&desk, first, &input, at, arrives);
            let mut shown = first.matches(SUMMARY).count();
            // The daemon can end too. A key that nobody showed is lost with it.
            if arrives && shown == 0 && is_known(&desk, &session).await {
                desk.daemon = None;
                desk.start();
            }
            let started = Instant::now();
            let mut again = 0;
            let mut turn = 0;
            while again == 0 && (shown == 0 || started.elapsed() < Duration::from_secs(1)) {
                assert!(started.elapsed() < PATIENCE, "lost: {round}");
                turn += 1;
                // Claude Code may start it anew without the key.
                let (event, key) = match turn % 3 {
                    1 => ("handover", Some(key.as_str())),
                    2 => ("handover", None),
                    _ => ("user-prompt-submit", Some(key.as_str())),
                };
                let next = desk.run(hook(&desk, &claude, event, key), &input).stdout;
                again = String::from_utf8(next).unwrap().matches(SUMMARY).count();
            }
            shown += again;
            assert!((1..=2).contains(&shown), "{shown} times: {round}");
            if !was_stopped {
                assert!(at >= 5, "only {at} steps");
                assert_eq!(shown, 1, "{round}");
                break;
            }
        }
    }
}
