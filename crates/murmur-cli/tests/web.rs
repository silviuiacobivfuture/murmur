//! `murmur web`: what it says about a phone that cannot connect.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use murmur_proto::{
    Facts, NearPhone, PageReach, PhoneState, PhoneSystem, Reach, Reply, Request, RoleFacts, Status,
};

fn pixel(state: PhoneState, since: Option<u64>) -> NearPhone {
    NearPhone {
        name: "pixel".into(),
        system: PhoneSystem::Android,
        state,
        since,
    }
}

fn found(phones: Option<Vec<NearPhone>>, page: Option<PageReach>) -> Option<Reach> {
    Some(Reach {
        phones,
        page,
        at: NOW,
    })
}

fn page_on() -> Status {
    Status {
        web: Some("http://100.64.0.1:47801/".into()),
        reach: found(Some(Vec::new()), None),
        ..status()
    }
}

fn with(phone: NearPhone) -> Status {
    Status {
        reach: found(Some(vec![phone]), None),
        ..page_on()
    }
}

/// The page is on the other machine of `status`.
fn page_there(reach: Option<Reach>) -> Status {
    let mut status = status();
    let url = Some("http://100.64.0.2:47801/".to_owned());
    let other = status.machines.iter_mut().find(|machine| !machine.is_this);
    let other = other.expect("a second machine");
    let roles = RoleFacts {
        page_url: url.clone(),
        serving: true,
        ..RoleFacts::default()
    };
    other.facts = Some(Facts {
        roles: Some(roles),
        ..other.facts.clone().unwrap_or_default()
    });
    status.roles.page_url = url;
    status.reach = reach;
    status
}

fn world(_peers: &str) -> World {
    World::new()
}

#[tokio::test]
async fn the_reason_a_phone_cannot_connect_is_named() {
    let hour = 3_600_000;
    for (state, expected) in [
        (
            page_on(),
            vec![
                "No phone of yours is in the tailnet.",
                "Install the Tailscale app",
            ],
        ),
        (
            with(pixel(PhoneState::Away, Some(NOW - 9 * hour))),
            vec![
                "pixel is not connected to your tailnet, so the page cannot open on it.",
                "It was connected 9h ago.",
                "Open the Tailscale app on it and switch it on.",
                "So that it stays connected: in the settings of Android, turn on Always-on",
                "lost: it cannot open the page",
            ],
        ),
        (
            with(pixel(PhoneState::Idle, None)),
            vec!["pixel is connected to your tailnet. It has not opened the page yet."],
        ),
        (
            with(pixel(PhoneState::Opened, Some(NOW - 120_000))),
            vec!["pixel opened the page 2m ago."],
        ),
        (
            Status {
                reach: found(None, None),
                ..page_on()
            },
            vec!["murmur cannot tell if your phone is connected."],
        ),
    ] {
        let mut world = World::new();
        world.env.width = Some(200);
        assert_eq!(world.run(&["web"], daemon(state, vec![])).await, 0);
        let text = world.out.text();
        for expected in expected {
            assert!(text.contains(expected), "{expected}: {text}");
        }
    }
}

/// The Human sits at a machine that does not serve the page. Before, nothing
/// was said there.
#[tokio::test]
async fn a_machine_without_the_page_says_the_same_and_whether_the_page_answers() {
    let away = Some(vec![pixel(PhoneState::Away, None)]);
    let mut world = World::new();
    world.env.width = Some(200);
    let state = page_there(found(away.clone(), Some(PageReach::Answers)));
    assert_eq!(world.run(&["web"], daemon(state, vec![])).await, 0);
    let text = world.out.text();
    let other = "This machine can open the page on";
    assert!(text.contains(other), "{text}");
    assert!(
        text.contains("pixel is not connected to your tailnet"),
        "{text}"
    );
    assert!(
        !text.contains("So that it stays connected"),
        "it was never there: {text}"
    );

    let mut world = World::new();
    world.env.width = Some(200);
    let state = page_there(found(away, Some(PageReach::Silent)));
    assert_eq!(world.run(&["web"], daemon(state.clone(), vec![])).await, 0);
    let text = world.out.text();
    assert!(
        text.contains("This machine gets no answer from the page on"),
        "{text}"
    );
    assert!(text.contains("TCP port 47801"), "{text}");

    // `doctor` counts a page that nobody can reach, and only names the phone.
    let mut world = World::new();
    world.env.width = Some(200);
    world.run(&["doctor"], daemon(state, vec![])).await;
    let text = world.out.text();
    assert!(text.contains("gets no answer from the page"), "{text}");
    assert!(
        text.contains("pixel is not connected to your tailnet: `murmur web` says"),
        "{text}"
    );
}

/// An older daemon says nothing about phones. Then nothing is claimed.
#[tokio::test]
async fn nothing_is_claimed_without_the_daemon() {
    let mut world = World::new();
    let state = Status {
        reach: None,
        ..page_on()
    };
    assert_eq!(world.run(&["web"], daemon(state, vec![])).await, 0);
    let text = world.out.text();
    assert!(
        text.contains("The web page is on") && !text.contains("Phone"),
        "{text}"
    );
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
            // Away at first. Then the Human opens the Tailscale app, then pairs.
            let phones = if asked > 6 {
                vec![label("pixel")]
            } else {
                vec![]
            };
            let state = match asked {
                ..=3 => PhoneState::Away,
                _ => PhoneState::Idle,
            };
            Reply::Status(Status {
                phones,
                ..with(pixel(state, None))
            })
        }
    };
    assert_eq!(world.run(&["web", "pair"], reply).await, 0);
    let text = world.out.text();
    assert!(text.contains("expires in 5m"), "{text}");
    assert!(text.contains("pixel is paired."), "{text}");
    // Said before the code, so that nobody scans it for nothing.
    let away = text
        .find("pixel is not connected to your tailnet")
        .expect(&text);
    assert!(away < text.find("Scan this").expect(&text), "{text}");
    let told = world.err.text();
    assert!(
        told.contains("pixel is connected to your tailnet"),
        "{told}"
    );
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
            Request::FindRooms => Reply::Rooms {
                rooms: vec![],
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
