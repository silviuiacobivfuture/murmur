//! Setup when another computer does not offer its session.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::sync::{Arc, Mutex};

use common::{CONNECTED, World, daemon, empty, healthy, label, ran, status, tailscale};
use murmur_cli::Host;
use murmur_proto::{FoundSession, Reply, Request};

const FIREWALL: &str = "/usr/libexec/ApplicationFirewall/socketfilterfw";

/// A world with two more computers of the same person.
fn with_others() -> World {
    let mut world = World::new();
    let peer = |name: &str, last: u8| {
        format!(
            r#""{name}":{{"HostName":"{name}","OS":"macOS","UserID":1,
            "TailscaleIPs":["100.64.0.{last}"],"Online":true}}"#
        )
    };
    let peers = format!(r#""Peer":{{{},{}}}"#, peer("silver", 8), peer("tower", 9));
    let state = CONNECTED.replace(r#""Peer":null"#, &peers);
    let program = tailscale(world.folder.path(), &state);
    world.env.tailnet = murmur_tailnet::Client::with_program(program);
    world.env.port = 47800;
    world
}

/// Nobody offers a session until the search was repeated `after` times.
fn offers(after: usize) -> impl FnMut(&Request) -> Reply + Send {
    let (mut searches, mut enrolled) = (0, false);
    move |request| match request {
        Request::Status if enrolled => Reply::Status(status()),
        Request::Status => Reply::Status(empty()),
        Request::FindSessions => {
            searches += 1;
            let address = "100.64.0.8:47800".parse().unwrap();
            if searches <= after {
                return Reply::Sessions {
                    sessions: vec![],
                    silent: vec![address],
                };
            }
            let session = FoundSession {
                id: [1; 16],
                name: label("main"),
                machine: label("studio"),
                address,
            };
            Reply::Sessions {
                sessions: vec![session],
                silent: vec![],
            }
        }
        Request::Join { .. } | Request::CreateSession { .. } => {
            enrolled = true;
            Reply::Done
        }
        _ => Reply::Done,
    }
}

#[tokio::test]
async fn setup_says_who_did_not_answer_and_looks_again() {
    let mut world = with_others();
    world.person(&["", "1", "1", "mini", "right words", "n"]);
    let code = world.run(&["setup"], offers(1)).await;
    let shown = world.err.text();
    assert_eq!(code, 0, "{shown}");
    assert!(shown.contains("silver  did not answer"), "{shown}");
    assert!(shown.contains("tower   answered, but"), "{shown}");
    assert!(shown.contains("Join main (on studio)"), "{shown}");
    assert!(matches!(world.changes().as_slice(),
        [Request::Join { through, .. }] if through.to_string() == "100.64.0.8:47800"));
}

#[tokio::test]
async fn a_computer_that_answers_can_be_joined_without_its_address() {
    let mut world = with_others();
    world.person(&["", "2", "mini", "right words", "n"]);
    let code = world.run(&["setup"], offers(9)).await;
    assert_eq!(code, 0, "{}", world.err.text());
    assert!(matches!(world.changes().as_slice(),
        [Request::Join { through, .. }] if through.to_string() == "100.64.0.9:47800"));
}

/// A Mac with its firewall on, which lets murmur through once it is told to.
fn mac(world: &mut World) {
    world.env.host = Host::new("macos", "aarch64", "", false);
    let allowed = Arc::new(Mutex::new(false));
    world.system(move |line| match line {
        l if l.ends_with("--getglobalstate") => ran(true, "Firewall is enabled. (State = 1)\n"),
        l if l.contains("--getappblocked") => match *allowed.lock().unwrap() {
            true => ran(
                true,
                "Incoming connection to the application is permitted\n",
            ),
            false => ran(true, "The application is not part of the firewall\n"),
        },
        l if l.contains("--unblockapp") => {
            *allowed.lock().unwrap() = true;
            ran(true, "")
        }
        other => healthy(other),
    });
}

#[tokio::test]
async fn setup_offers_to_let_murmur_through_the_firewall_of_a_mac() {
    for (answer, changes) in [("", true), ("n", false)] {
        let mut world = with_others();
        mac(&mut world);
        world.person(&["", answer, "1", "mini", "right words", "n"]);
        let code = world.run(&["setup"], offers(0)).await;
        assert_eq!(code, 0, "{}", world.err.text());
        let log = world.commands.lock().unwrap().join("\n");
        let allowed = log.contains(&format!("sudo {FIREWALL} --unblockapp /opt/murmur"));
        assert_eq!(allowed, changes, "{log}");
    }
}

#[tokio::test]
async fn doctor_finds_and_repairs_the_firewall_of_a_mac() {
    let mut world = World::new();
    mac(&mut world);
    world.alone(&["service", "enable"]).await;
    world.run(&["doctor"], daemon(status(), vec![])).await;
    assert!(world.out.text().contains("does not list murmur"));
    let fix = ["doctor", "--fix", "--yes"];
    world.run(&fix, daemon(status(), vec![])).await;
    assert!(world.out.text().contains("it lets murmur through"));
}
