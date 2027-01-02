#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::ffi::OsString;

use common::{World, agent, daemon, label, message, status};
use murmur_cli::{Extra, run_with};
use murmur_client::{Lines, Listener};
use murmur_proto::{Activity, AgentStatus, Direction, Moving, Reply, Request, Transfer};

fn daemon_command() -> Extra {
    let command = clap::Command::new("daemon")
        .about("Run the daemon")
        .arg(clap::Arg::new("port").long("port"));
    Extra::new(command, |matches| async move {
        let port = matches.get_one::<String>("port").unwrap();
        port.parse().unwrap()
    })
}

#[tokio::test]
async fn the_binary_can_add_commands() {
    let mut world = World::new();
    let args = |line: &str| line.split(' ').map(OsString::from).collect::<Vec<_>>();
    let line = args("murmur daemon --port 42");
    assert_eq!(
        run_with(line, vec![daemon_command()], &mut world.env).await,
        42
    );
    let line = args("murmur --help");
    assert_eq!(
        run_with(line, vec![daemon_command()], &mut world.env).await,
        0
    );
    let help = world.out.text();
    assert!(
        help.contains("status bars and scripts\n  daemon     Run the daemon"),
        "{help}"
    );
    for text in [
        "Exit codes",
        "  setup ",
        "  policy ",
        "  explain ",
        "--json",
    ] {
        assert!(help.contains(text), "{text}: {help}");
    }
    // Only the binary's own command has no group.
    let more = help.split_once("status bars and scripts\n").unwrap().1;
    assert_eq!(more.lines().take_while(|l| !l.is_empty()).count(), 1);
}

#[tokio::test]
async fn every_command_has_help() {
    for command in [
        "setup",
        "join",
        "leave",
        "room",
        "status",
        "agents",
        "send",
        "tell",
        "router",
        "inbox",
        "history",
        "clip",
        "files",
        "transfers",
        "approvals",
        "policy",
        "defaults",
        "machines",
        "web",
        "watch",
        "service",
        "fix",
        "doctor",
        "explain",
    ] {
        let mut world = World::new();
        assert_eq!(world.alone(&[command, "--help"]).await, 0, "{command}");
        assert!(world.out.text().contains("Usage: murmur"), "{command}");
    }
}

/// Sends a few activities and then closes, as when the daemon stops.
async fn follow(world: &mut World, line: &[&str]) -> u8 {
    let mut listener = Listener::bind(&world.env.socket).await.unwrap();
    let (first, mut second) = (status(), status());
    second.machines[1].online = true;
    second.machines[0].agents[1] = agent("notes", "New title", AgentStatus::Working, "Reading");
    let server = tokio::spawn(async move {
        loop {
            let mut lines = Lines::new(listener.accept().await.unwrap());
            let (first, second) = (first.clone(), second.clone());
            tokio::spawn(async move {
                let mut asked = 0;
                while let Ok(Some(request)) = lines.read::<Request>().await {
                    if request == Request::Subscribe {
                        // Let the first state be read before it changes.
                        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
                        let transfer = Transfer {
                            picture: None,
                            set: None,
                            cancelled: false,
                            why: None,
                            id: 1,
                            direction: Direction::Receiving,
                            what: Moving::File,
                            machine: label("laptop"),
                            name: "a.png".into(),
                            done: 50,
                            total: 100,
                            failed: false,
                        };
                        for activity in [
                            Activity::StatusChanged,
                            Activity::HistoryChanged,
                            Activity::Moved(transfer),
                            Activity::ApprovalNeeded(message(9, "ok?")),
                        ] {
                            lines.write(&Reply::Activity(activity)).await.unwrap();
                        }
                        return;
                    }
                    asked += 1;
                    let state = if asked > 3 {
                        second.clone()
                    } else {
                        first.clone()
                    };
                    let items = if asked > 3 {
                        vec![message(20, "new"), message(1, "old")]
                    } else {
                        vec![message(1, "old")]
                    };
                    let reply = daemon(state, items)(&request);
                    lines.write(&reply).await.unwrap();
                }
            });
        }
    });
    let code = world.alone(line).await;
    server.abort();
    code
}

#[tokio::test]
async fn watching_without_a_terminal_prints_changes_as_lines() {
    let mut world = World::new();
    assert_eq!(follow(&mut world, &["watch"]).await, 3);
    let text = world.out.text();
    for part in [
        "laptop is online",
        "New title (notes@desk) is working: Reading",
        "reviewer@laptop → builder@desk [awaiting approval]: new",
        "a.png with laptop: 50%",
        "approval needed for bbbbbb-9: ok?",
    ] {
        assert!(text.contains(part), "{part}: {text}");
    }
    assert!(!text.contains("old"), "{text}");
    assert!(world.err.text().contains("daemon.disconnected"));
}

#[tokio::test]
async fn watching_as_json_prints_one_object_per_line() {
    let mut world = World::new();
    assert_eq!(follow(&mut world, &["watch", "--json"]).await, 3);
    let text = world.out.text();
    let lines: Vec<serde_json::Value> = text
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(lines.len(), 5);
    assert_eq!(lines[0]["activity"], "status_changed");
    assert_eq!(lines[4]["error"]["code"], "daemon.disconnected");
}
