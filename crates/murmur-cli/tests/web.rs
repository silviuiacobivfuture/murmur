//! `murmur web`: what it says about a phone that cannot connect.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use murmur_proto::{Reply, Request, Status, Visit};

fn tailnet(peers: &str) -> String {
    CONNECTED.replace(r#""Peer":null"#, &format!(r#""Peer":{{{peers}}}"#))
}

fn phone(online: bool, owner: u8) -> String {
    format!(
        r#""a":{{"HostName":"localhost","DNSName":"pixel.example.ts.net.","OS":"android",
        "UserID":{owner},"TailscaleIPs":["100.64.0.9"],"Online":{online}}}"#
    )
}

fn page_on() -> Status {
    Status {
        web: Some("http://100.64.0.1:47801/".into()),
        ..status()
    }
}

fn world(peers: &str) -> World {
    let mut world = World::new();
    let program = tailscale(world.folder.path(), &tailnet(peers));
    world.env.tailnet = murmur_tailnet::Client::with_program(program);
    world
}

#[tokio::test]
async fn the_reason_a_phone_cannot_connect_is_named() {
    let visit = Visit {
        address: "100.64.0.9".parse().unwrap(),
        at: NOW - 120_000,
    };
    let reached = Status {
        visits: vec![visit],
        sessions: Vec::new(),
        ..page_on()
    };
    for (peers, state, expected) in [
        (String::new(), page_on(), "sees no phone of yours"),
        (phone(true, 2), page_on(), "sees no phone of yours"),
        (
            phone(false, 1),
            page_on(),
            "pixel is in your tailnet, but offline",
        ),
        (phone(true, 1), page_on(), "has not reached the page"),
        (phone(true, 1), page_on(), "log out of Tailscale there"),
        (phone(true, 1), reached, "pixel reached the page 2m ago"),
    ] {
        let mut world = world(&peers);
        assert_eq!(world.run(&["web"], daemon(state, vec![])).await, 0);
        let text = world.out.text();
        assert!(text.contains(expected), "{expected}: {text}");
    }
}

#[tokio::test]
async fn a_page_that_is_off_needs_no_diagnosis() {
    let mut world = world("");
    world.run(&["web"], daemon(status(), vec![])).await;
    let text = world.out.text();
    assert!(text.contains("The web page is off") && !text.contains("Phone"));
}

#[tokio::test]
async fn pairing_offers_to_turn_the_page_on_and_waits_for_the_phone() {
    let mut world = world("");
    world.env.width = Some(80);
    world.person(&["y"]);
    let (mut on, mut asked) = (false, 0);
    let reply = move |request: &Request| match request {
        Request::SetWeb { enabled } => {
            on = *enabled;
            Reply::Done
        }
        Request::PairPhone => Reply::PairCode {
            url: "http://100.64.0.1:47801/#pair=abcdef".into(),
            expires: NOW + 299_000,
        },
        _ if !on => Reply::Status(status()),
        _ => {
            asked += 1;
            let phones = if asked > 1 {
                vec![label("pixel")]
            } else {
                vec![]
            };
            Reply::Status(Status {
                phones,
                ..page_on()
            })
        }
    };
    assert_eq!(world.run(&["web", "pair"], reply).await, 0);
    let text = world.out.text();
    assert!(text.contains("expires in 5m"), "{text}");
    assert!(text.contains("pixel is paired."), "{text}");
}

#[tokio::test]
async fn pairing_changes_nothing_after_a_no() {
    let mut world = world("");
    world.person(&["n"]);
    let code = world.run(&["web", "pair"], daemon(status(), vec![])).await;
    assert_eq!(code, 4);
    assert!(world.changes().is_empty());
}

#[tokio::test]
async fn setup_says_that_the_page_is_on_and_how_to_pair() {
    let line = ["setup", "--create", "home", "--password-stdin", "--yes"];
    for page in [None, Some("http://100.64.0.2:47801/")] {
        let mut world = World::new();
        world.stdin("correct horse battery\n");
        let mut enrolled = false;
        let reply = move |request: &Request| match request {
            Request::Status if enrolled => Reply::Status(Status {
                web: page.map(Into::into),
                ..status()
            }),
            Request::Status => Reply::Status(empty()),
            Request::FindSessions => Reply::Sessions {
                sessions: vec![],
                silent: vec![],
            },
            _ => {
                enrolled = true;
                Reply::Done
            }
        };
        let code = world.run(&line, reply).await;
        assert_eq!(code, 0, "{}", world.err.text());
        let shown = world.err.text();
        let says = |what: &str| shown.contains(what);
        assert_eq!(says("page for phones is on"), page.is_some(), "{shown}");
        assert_eq!(says("murmur web pair"), page.is_some());
        assert_eq!(says("murmur web disable"), page.is_some());
    }
}
