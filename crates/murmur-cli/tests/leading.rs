//! Choosing, starting and waiting for an orchestrator.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use murmur_proto::{Facts, Failure, Holder, Holding, Leading, Request, RoleFacts};

fn start(machine: &str, folder: Option<&str>) -> Request {
    Request::StartOrchestrator {
        machine: label(machine),
        folder: folder.map(Into::into),
    }
}

#[tokio::test]
async fn an_orchestrator_starts_where_the_human_says_or_at_home() {
    let mut away = with_roles();
    away.roles.home = Some(Holder {
        state: Holding::Replaced,
        standing_in: Some(label("laptop")),
        ..holder("desk")
    });
    let base = ["agents", "orchestrator", "--start"];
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
    led.orchestrator = Some("builder@desk".parse().unwrap());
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
    let (code, world) = run(&["agents", "orchestrator", "--wait"]).await;
    assert_eq!(code, 0);
    assert_eq!(world.changes(), [Request::WaitForOrchestrator]);
    let (_, world) = run(&["agents", "orchestrator", "builder@desk"]).await;
    assert_eq!(world.changes(), [Request::SetOrchestrator { agent }]);
    for wrong in [
        &["agents", "orchestrator"][..],
        &["agents", "orchestrator", "--wait", "--start"],
        &["agents", "orchestrator", "--wait", "--folder", "/work"],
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
