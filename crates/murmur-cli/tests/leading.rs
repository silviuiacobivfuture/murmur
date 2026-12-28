//! Choosing, starting and waiting for a lead.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use murmur_proto::{Facts, Failure, Holder, Holding, Leading, Request, RoleFacts};

fn start(machine: &str, folder: Option<&str>) -> Request {
    Request::StartLead {
        machine: label(machine),
        folder: folder.map(Into::into),
    }
}

#[tokio::test]
async fn a_lead_starts_where_the_human_says_or_at_home() {
    let mut away = with_roles();
    away.roles.lead_on = Some(Holder {
        state: Holding::Replaced,
        standing_in: Some(label("laptop")),
        ..holder("desk")
    });
    let base = ["lead", "--start"];
    for (more, status, expected) in [
        (&[][..], with_roles(), start("desk", None)),
        (&[], away, start("laptop", None)),
        (
            &["laptop", "--folder", "/work/api"],
            with_roles(),
            start("laptop", Some("/work/api")),
        ),
    ] {
        let mut world = World::new();
        let line = [&base[..], more].concat();
        let code = world.run(&line, daemon(status, vec![])).await;
        assert_eq!(code, 0, "{}", world.err.text());
        assert_eq!(world.changes(), [expected]);
        assert!(world.out.text().contains("within 90 seconds"));
    }

    // One that works is not replaced by accident.
    let mut led = with_roles();
    led.roles.leading = Leading::Here;
    led.lead = Some("builder@desk".parse().unwrap());
    let mut world = World::new();
    world.person(&["n"]);
    assert_ne!(world.run(&base, daemon(led.clone(), vec![])).await, 0);
    assert!(world.changes().is_empty());
    let mut world = World::new();
    let line = [&base[..], &["desk", "--yes"]].concat();
    assert_eq!(world.run(&line, daemon(led, vec![])).await, 0);
    assert_eq!(world.changes(), [start("desk", None)]);
}

#[tokio::test]
async fn waiting_choosing_and_the_wrong_mix() {
    let mut state = with_roles();
    let agent: murmur_core::Address = "builder@desk".parse().unwrap();
    state.roles.leading = Leading::Away {
        agent: agent.clone(),
        since: NOW - 300_000,
        restartable: true,
        failure: Some(Failure {
            code: "start.not_allowed".into(),
            message: "laptop does not allow it".into(),
            why: "a reason".into(),
            fix: "a fix".into(),
        }),
    };
    let run = async |line: &[&str]| {
        let mut world = World::new();
        let code = world.run(line, daemon(state.clone(), vec![])).await;
        (code, world)
    };
    let (code, world) = run(&["lead", "--wait"]).await;
    assert_eq!(code, 0);
    assert_eq!(world.changes(), [Request::WaitForLead]);
    let (_, world) = run(&["lead", "builder@desk"]).await;
    assert_eq!(world.changes(), [Request::SetLead { agent }]);
    for wrong in [
        &["lead", "--wait", "--start"][..],
        &["lead", "--wait", "--folder", "/work"],
        &["lead", "--on", "laptop", "--start"],
        &["lead", "--on", "laptop", "builder@desk"],
    ] {
        let (code, world) = run(wrong).await;
        assert_eq!((code, world.changes().len()), (2, 0), "{wrong:?}");
    }
    let mut world = World::new();
    world.env.width = Some(100);
    world.run(&["status"], daemon(state, vec![])).await;
    let text = world.out.text();
    assert!(text.contains("laptop does not allow it"), "{text}");
    assert!(text.contains("murmur agents restart builder@desk"));
}

#[tokio::test]
async fn who_leads_and_where_new_ones_start_is_shown() {
    let mut led = with_roles();
    led.roles.leading = Leading::Here;
    led.lead = Some("builder@desk".parse().unwrap());
    let mut world = World::new();
    assert_eq!(world.run(&["lead"], daemon(led.clone(), vec![])).await, 0);
    assert!(world.changes().is_empty());
    let text = world.out.text();
    assert!(text.contains("Lead          builder@desk"), "{text}");
    assert!(text.contains("New leads on  desk  this one"), "{text}");

    let mut world = World::new();
    let code = world.run(&["lead", "--json"], daemon(led, vec![])).await;
    assert_eq!(code, 0);
    let json = world.json();
    for name in ["lead", "starts_on", "home", "request"] {
        assert!(json.get(name).is_some(), "{name}: {json}");
    }
    assert_eq!(json["starts_on"], json["home"]);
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
    assert!(world.out.text().contains("murmur pin set"));
}
