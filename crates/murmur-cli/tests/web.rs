//! `murmur web`: who serves the page, moving it, the devices, and a phone that cannot
//! connect.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use murmur_proto::{
    Facts, NearPhone, PageAsk, PageReach, PhoneId, PhoneState, PhoneSystem, Reach, Reply, Request,
    RoleFacts, SignIn, Status,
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
        text.contains("http://100.64.0.1:47801/") && !text.contains("pixel"),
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
async fn the_address_for_a_phone_offers_to_turn_the_page_on() {
    let mut world = world("");
    world.env.width = Some(80);
    world.person(&["y"]);
    let mut on = false;
    let reply = move |request: &Request| match request {
        Request::SetWeb { enabled } => {
            on = *enabled;
            Reply::Done
        }
        _ if !on => Reply::Status(status()),
        _ => Reply::Status(with(pixel(PhoneState::Away, None))),
    };
    assert_eq!(world.run(&["web", "phone"], reply).await, 0);
    let text = world.out.text();
    // Said before the picture, so that nobody scans it for nothing.
    let away = text
        .find("pixel is not connected to your tailnet")
        .expect(&text);
    assert!(away < text.find("Point the camera").expect(&text), "{text}");
    assert!(text.contains("http://100.64.0.1:47801/"), "{text}");
    assert!(text.contains("Type the password of murmur there"), "{text}");

    let mut world = World::new();
    world.person(&["n"]);
    let code = world.run(&["web", "phone"], daemon(status(), vec![])).await;
    assert_eq!(code, 4);
    assert!(world.changes().is_empty());
}

#[tokio::test]
async fn who_serves_the_page_and_why_is_shown() {
    let mut state = with_roles();
    let run = async |state: Status| {
        let mut world = World::new();
        world.env.width = Some(200);
        assert_eq!(world.run(&["web"], daemon(state, vec![])).await, 0);
        world.out.text()
    };
    let text = run(state.clone()).await;
    assert!(
        text.contains("desk serves it for 1h. murmur picked it."),
        "{text}"
    );
    assert!(text.contains("http://100.64.0.2:47801/"), "{text}");

    let info = state.roles.page.as_mut().unwrap();
    info.picked = Some(label("laptop"));
    info.machines[1].online = false;
    info.new = vec![sign_in()];
    let text = run(state.clone()).await;
    assert!(
        text.contains("You picked laptop, which is not there."),
        "{text}"
    );
    assert!(text.contains("is away"), "{text}");
    assert!(
        text.contains("! pixel signed in 1m ago, from 100.64.0.9, on laptop."),
        "{text}"
    );
    assert!(text.contains("murmur web end pixel"), "{text}");

    // No machine may.
    state.web = None;
    let info = state.roles.page.as_mut().unwrap();
    (info.machine, info.is_here) = (None, false);
    info.machines[0].never = true;
    let text = run(state).await;
    assert!(
        text.contains("No machine that may serve the page is on."),
        "{text}"
    );
}

fn sign_in() -> SignIn {
    SignIn {
        at: NOW - 60_000,
        device: PhoneId([7; 16]),
        name: label("pixel"),
        from: "100.64.0.9".parse().unwrap(),
        machine: label("laptop"),
    }
}

#[tokio::test]
async fn each_command_asks_for_one_thing() {
    let laptop = || label("laptop");
    for (line, expected) in [
        (
            &["web", "move", "laptop"][..],
            Request::Page(PageAsk::Move { to: Some(laptop()) }),
        ),
        (
            &["web", "move", "--auto"],
            Request::Page(PageAsk::Move { to: None }),
        ),
        (
            &["web", "never", "laptop"],
            Request::Page(PageAsk::Never {
                machine: laptop(),
                never: true,
            }),
        ),
        (
            &["web", "never", "laptop", "--off"],
            Request::Page(PageAsk::Never {
                machine: laptop(),
                never: false,
            }),
        ),
        (
            &["web", "known", "pixel"],
            Request::Page(PageAsk::Known {
                device: PhoneId([7; 16]),
            }),
        ),
        (
            &["web", "end", "pixel", "--yes"],
            Request::RevokePhone {
                phone: label("pixel"),
            },
        ),
        (
            &["web", "end", "--all", "--yes"],
            Request::Page(PageAsk::EndAll { keep: None }),
        ),
    ] {
        let mut world = World::new();
        let mut state = with_roles();
        state.roles.page.as_mut().unwrap().new = vec![sign_in()];
        let code = world.run(line, daemon(state, vec![])).await;
        assert_eq!(code, 0, "{line:?}: {}", world.err.text());
        assert_eq!(world.changes(), [expected], "{line:?}");
    }
    for wrong in [
        &["web", "move"][..],
        &["web", "move", "laptop", "--auto"],
        &["web", "end"],
        &["web", "known", "stranger"],
    ] {
        let mut world = World::new();
        assert_eq!(world.run(wrong, daemon(with_roles(), vec![])).await, 2);
        assert!(world.changes().is_empty(), "{wrong:?}");
    }
}

#[tokio::test]
async fn setup_says_that_the_page_is_on_and_how_to_open_it() {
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
        assert_eq!(says("murmur web phone"), page.is_some());
        assert_eq!(says("murmur web disable"), page.is_some());
    }
}
