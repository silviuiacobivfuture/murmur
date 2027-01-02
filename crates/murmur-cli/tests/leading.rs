//! Who leads, where and why. Nobody chooses it here.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use murmur_proto::{
    Facts, LeadAsk, LeadChange, LeadGone, LeadLack, Leading, Reply, Request, RoleFacts, RoomAsk,
    Sender, ShownNotes, Status,
};

/// The room has no lead, and murmur needs the Human for one.
fn leaderless(missing: Option<String>, asks: Option<LeadAsk>) -> Status {
    let mut state = with_roles();
    state.lead = None;
    state.roles.leading = Leading::Away {
        removed: false,
        agent: "builder@desk".parse().unwrap(),
        since: NOW - 300_000,
        restartable: true,
        missing,
        failure: None,
    };
    state.roles.lead_asks = asks;
    state
}

/// Each way that older programs had to choose, start, replace or remove a lead.
#[tokio::test]
async fn no_command_chooses_a_lead() {
    for line in [
        &["lead", "builder@desk"][..],
        &["lead", "--start"],
        &["lead", "--start", "laptop"],
        &["lead", "--wait"],
        &["lead", "--on", "laptop"],
        &["lead", "--folder", "/work"],
        &["lead", "--notes", "builder@desk"],
        &[
            "agents",
            "remove",
            "builder@desk",
            "--next",
            "nobody",
            "--yes",
        ],
        &[
            "agents",
            "remove",
            "builder@desk",
            "--next",
            "reviewer@desk",
        ],
        &["agents", "start", "--lead"],
    ] {
        let mut world = World::new();
        let status = leaderless(None, Some(LeadAsk::Repair));
        let code = world.run(line, daemon(status, vec![])).await;
        assert_eq!((code, world.changes().len()), (2, 0), "{line:?}");
    }
}

#[tokio::test]
async fn the_lead_is_not_removed() {
    let mut world = World::new();
    let status = with_roles();
    let refuses = move |request: &Request| match request {
        Request::DismissAgent { next: None, .. } => common::refuse("lead.stays"),
        _ => Reply::Status(status.clone()),
    };
    let line = ["agents", "remove", "builder@desk", "--yes"];
    assert_ne!(world.run(&line, refuses).await, 0);
    assert!(world.err.text().contains("lead.stays"));
}

/// While murmur helps itself, the Human has nothing to do and is not asked.
#[tokio::test]
async fn the_human_is_asked_only_for_what_murmur_cannot_do() {
    for (asks, is_asked) in [(None, false), (Some(LeadAsk::AllowStart), true)] {
        let mut world = World::new();
        world.env.width = Some(200);
        let status = leaderless(Some(LeadLack::NotAllowed.words()), asks);
        assert_eq!(world.run(&["status"], daemon(status, vec![])).await, 0);
        let text = world.out.text();
        assert_eq!(
            text.contains("murmur agents allow-start on"),
            is_asked,
            "{text}"
        );
        assert!(text.contains("murmur looks for another one"), "{text}");
    }
}

#[tokio::test]
async fn who_leads_is_shown() {
    let mut led = with_roles();
    led.roles.leading = Leading::Here;
    led.lead = Some("builder@desk".parse().unwrap());
    led.roles.lead_place = Some("murmur chose desk, as it is the most reliable.".into());
    let mut world = World::new();
    assert_eq!(world.run(&["lead"], daemon(led.clone(), vec![])).await, 0);
    assert!(world.changes().is_empty());
    let text = world.out.text();
    assert!(text.contains("Lead          builder@desk"), "{text}");
    assert!(text.contains("the most reliable"), "{text}");

    let mut world = World::new();
    let code = world.run(&["lead", "--json"], daemon(led, vec![])).await;
    assert_eq!(code, 0);
    let json = world.json();
    for name in ["lead", "change", "leading", "place", "asks"] {
        assert!(json.get(name).is_some(), "{name}: {json}");
    }
}

#[tokio::test]
async fn who_allows_a_start_is_shown() {
    let mut state = with_roles();
    let roles = RoleFacts {
        start_allowed: true,
        folders: vec!["/work/api".into()],
        ..RoleFacts::default()
    };
    state.machines[1].facts = Some(Facts {
        roles: Some(roles),
        ..Facts::default()
    });
    let line = ["agents", "allow-start"];
    let mut world = World::new();
    world.run(&line, daemon(state.clone(), vec![])).await;
    let text = world.out.text();
    assert!(text.contains("laptop  yes\n    in /work/api"), "{text}");
    let mut world = World::new();
    let json = [&line[..], &["--json"]].concat();
    world.run(&json, daemon(state.clone(), vec![])).await;
    assert_eq!(world.json()["machines"][1]["allowed"], true);
    let mut world = World::new();
    let on = [&line[..], &["on"]].concat();
    world.run(&on, daemon(state, vec![])).await;
    assert_eq!(world.changes(), [Request::AllowStart { allowed: true }]);
    // The daemon refuses it without a PIN, and says so itself.
    assert!(!world.out.text().contains("murmur pin set"));
}

#[tokio::test]
async fn why_another_one_leads_and_what_is_missing_is_said() {
    let mut state = with_roles();
    state.lead = Some("builder@desk".parse().unwrap());
    state.roles.leading = Leading::Here;
    let before = "api@laptop".parse().unwrap();
    let change = LeadChange::new(
        NOW - 60_000,
        state.lead.as_ref().unwrap(),
        before,
        LeadGone::MachineAway,
        true,
    );
    state.roles.lead_change = Some(change);
    let mut world = World::new();
    world.env.width = Some(200);
    assert_eq!(world.run(&["lead"], daemon(state.clone(), vec![])).await, 0);
    let text = world.out.text();
    assert!(text.contains("laptop cannot be reached"), "{text}");

    state.roles.leading = Leading::Away {
        removed: false,
        agent: "builder@desk".parse().unwrap(),
        since: NOW - 300_000,
        restartable: false,
        failure: None,
        missing: Some(LeadLack::NoPin.words()),
    };
    state.roles.lead_asks = Some(LeadAsk::Repair);
    for line in ["lead", "status"] {
        let mut world = World::new();
        world.env.width = Some(200);
        assert_eq!(world.run(&[line], daemon(state.clone(), vec![])).await, 0);
        let text = world.out.text();
        assert!(text.contains("murmur pin set"), "{text}");
    }
}

#[tokio::test]
async fn the_notes_of_the_leads_are_shown() {
    let notes = vec![ShownNotes {
        by: "builder@desk".parse().unwrap(),
        at: NOW - 60_000,
        text: "Ann wants cards first.\u{1b}[31m".into(),
    }];
    let status = with_roles();
    let replies = move |request: &Request| match request {
        Request::Room(RoomAsk::LeadNotes { from, text }) => {
            assert_eq!((from, text), (&Sender::User, &None));
            Reply::LeadNotes {
                notes: notes.clone(),
            }
        }
        _ => Reply::Status(status.clone()),
    };
    let mut world = World::new();
    assert_eq!(world.run(&["lead", "--notes"], replies).await, 0);
    let text = world.out.text();
    assert!(text.contains("Ann wants cards first."), "{text}");
    assert!(text.contains("builder@desk") && !text.contains('\u{1b}'));
}
