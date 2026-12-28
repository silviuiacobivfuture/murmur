//! Commands, options and output of 0.3.0, which scripts and habits rely on. Each
//! must go on doing the same for good. Requests are compared as they are sent.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use murmur_proto::{Reply, Request, Status};
use serde_json::{Value, json};

/// Read from JSON, so that no name of the code is in here.
fn read<T: serde::de::DeserializeOwned>(value: Value) -> T {
    serde_json::from_value(value).unwrap()
}

/// Desk and laptop, in two of these.
fn two() -> Status {
    let mut status = serde_json::to_value(with_roles()).unwrap();
    let one = |name: &str| {
        json!({"id": name.repeat(4), "name": name, "owner": null, "is_own": true,
            "is_shown": name == "home", "machines": 2, "online": 2, "waiting": 0, "agents": []})
    };
    status["sessions"] = json!([one("home"), one("office")]);
    status["role_requests"] = json!([{"id": {"author": vec![0xaa; 32], "sequence": 5},
        "role": "home", "from": "desk", "holder": "desk", "to": "laptop", "at": NOW,
        "holder_accepted": false, "receiver_accepted": false, "is_side": true,
        "is_page": false}]);
    status["orchestrator"] = json!({"agent": "builder", "machine": "desk"});
    read(status)
}

fn empty_inbox() -> Reply {
    read(json!({"reply": "inbox", "more": false, "items": []}))
}

fn machine(request: &str, name: &str) -> Value {
    json!({"request": request, "machine": name, "folder": null})
}

#[tokio::test]
async fn old_commands_ask_for_the_same() {
    let to = json!({"agent": "builder", "machine": "desk"});
    let role = json!({"request": "ask_role", "role": "home", "to": "laptop"});
    let select = json!({"request": "select", "session": "office"});
    let password = json!({"request": "change_password", "password": "a new password",
        "current": null});
    let new = json!({"request": "create_session", "session": "third", "machine": "den",
        "password": "a new password", "another": true});
    for (line, expected) in [
        ("session", vec![]),
        ("session list", vec![]),
        ("session home", vec![json!({"request": "inbox"})]),
        (
            "session home laptop",
            vec![role, json!({"request": "inbox"})],
        ),
        ("session password --password-stdin", vec![password]),
        (
            "session new third --machine den --password-stdin",
            vec![new],
        ),
        ("--session office status", vec![select.clone()]),
        ("status --session office", vec![select]),
        (
            "agents orchestrator builder@desk",
            vec![json!({"request": "set_orchestrator", "agent": to})],
        ),
        (
            "agents orchestrator --wait",
            vec![json!({"request": "wait_for_orchestrator"})],
        ),
        (
            "agents orchestrator --start laptop --yes",
            vec![machine("start_orchestrator", "laptop")],
        ),
        (
            "agents orchestrator --start --yes",
            vec![machine("start_orchestrator", "desk")],
        ),
    ] {
        let mut world = World::new();
        world.stdin("a new password\n");
        let line: Vec<_> = line.split(' ').collect();
        let mut others = daemon(two(), vec![]);
        let answer = move |request: &Request| match request {
            Request::Inbox => empty_inbox(),
            other => others(other),
        };
        let code = world.run(&line, answer).await;
        assert_eq!(code, 0, "{line:?}: {}", world.err.text());
        let asked: Vec<_> = world.changes();
        let asked: Vec<Value> = asked
            .iter()
            .map(|r| serde_json::to_value(r).unwrap())
            .collect();
        assert_eq!(asked, expected, "{line:?}");
    }
}

/// Also what comes after `setup` and `join`, without running them.
#[test]
fn old_lines_still_make_sense() {
    for line in [
        "murmur setup --create home --machine desk --password-stdin --no-pin -y",
        "murmur setup --join home --through 100.64.0.1",
        "murmur join home --another",
        "murmur history --session home",
    ] {
        let line: Vec<_> = line.split(' ').map(String::from).collect();
        murmur_cli::check(&line).unwrap();
    }
}

#[tokio::test]
async fn output_as_json_keeps_its_old_names() {
    for (line, path, expected) in [
        ("status", "/session", json!("home")),
        ("status", "/sessions/1/name", json!("office")),
        ("status", "/orchestrator/agent", json!("builder")),
        ("status", "/roles/home/machine", json!("desk")),
        ("session list", "/sessions/0/name", json!("home")),
        ("session home", "/home/machine", json!("desk")),
        ("session home", "/request/role", json!("home")),
        ("agents", "/agents/0/orchestrator", json!(true)),
        ("agents", "/agents/1/orchestrator", json!(false)),
        ("requests", "/requests/0/session", json!("home")),
        ("net", "/session", json!("office-net")),
    ] {
        let mut world = World::new();
        let mut line: Vec<_> = line.split(' ').collect();
        line.push("--json");
        let mut reads = daemon(two(), vec![]);
        let answer = move |request: &Request| match request {
            Request::Inbox => empty_inbox(),
            Request::Nets => read(
                json!({"reply": "nets", "trusted": [], "session": "office-net",
                "active": null, "found": []}),
            ),
            other => reads(other),
        };
        assert_eq!(
            world.run(&line, answer).await,
            0,
            "{line:?}: {}",
            world.err.text()
        );
        let told = world.json();
        assert_eq!(told.pointer(path), Some(&expected), "{line:?}: {told}");
    }
}

/// An event stays as it is, since a script looks for its only name.
#[tokio::test]
async fn events_as_json_have_one_name() {
    let mut world = World::new();
    let event = json!({"orchestrator": {"machine": vec![0xaa; 32], "agent": "builder"}});
    let items = vec![item(3, read(event), None)];
    let code = world
        .run(&["history", "--json"], daemon(two(), items))
        .await;
    assert_eq!(code, 0);
    let told = world.json();
    let event = told["items"][0]["event"].as_object().unwrap();
    assert_eq!(event.keys().collect::<Vec<_>>(), ["orchestrator"]);
}

#[tokio::test]
async fn old_error_codes_are_still_explained() {
    for code in [
        "session.already_joined",
        "session.ambiguous",
        "session.clock",
        "session.join_incomplete",
        "session.name_taken",
        "session.none",
        "session.none_found",
        "session.not_found",
        "session.not_offered",
        "session.password_needs_terminal",
        "session.removed",
        "session.unknown",
        "orchestrator.away",
        "main.not_in_session",
        "ui.no_session",
    ] {
        let mut world = World::new();
        assert_eq!(world.alone(&["explain", code]).await, 0, "{code}");
        let text = world.out.text();
        assert!(!text.contains("orchestrator"), "{code}: {text}");
    }
}

#[tokio::test]
async fn old_names_of_guide_pages_lead_somewhere() {
    for page in ["sessions", "orchestrator", "session"] {
        let mut world = World::new();
        assert_eq!(world.alone(&["docs", page]).await, 0, "{page}");
        let text = world.out.text();
        assert!(text.contains("room") || text.contains("lead"), "{text}");
    }
}
