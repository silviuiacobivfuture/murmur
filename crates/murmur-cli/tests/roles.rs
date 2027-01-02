//! What one machine alone did before 0.9, and what may not be done by an agent.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use murmur_proto::{PageAsk, Reply, Request};

#[tokio::test]
async fn an_agent_cannot_allow_a_start() {
    let mut world = World::new();
    world.env.inside_claude = true;
    let on = ["agents", "allow-start", "on"];
    assert_eq!(world.run(&on, daemon(with_roles(), vec![])).await, 2);
    assert!(world.changes().is_empty());
    // What only takes something away is no danger.
    let off = ["agents", "allow-start", "off"];
    let mut world = World::new();
    assert_eq!(world.run(&off, daemon(with_roles(), vec![])).await, 0);
    assert_eq!(world.changes(), [Request::AllowStart { allowed: false }]);
}

/// People have the old commands in their fingers and in scripts.
#[tokio::test]
async fn an_old_command_changes_nothing_and_names_the_new_one() {
    for (line, hint) in [
        (&["main"][..], "murmur web"),
        (&["main", "laptop"], "murmur web move laptop"),
        (&["main", "order", "laptop"], "murmur web never"),
        (&["main", "--json"], "murmur web"),
        (&["web", "pair"], "murmur web phone"),
        (&["web", "revoke", "pixel"], "murmur web end pixel"),
        (&["lead", "--on", "laptop"], "murmur lead --start laptop"),
    ] {
        let mut world = World::new();
        let code = world.run(line, daemon(with_roles(), vec![])).await;
        assert_eq!(code, 2, "{line:?}");
        assert!(world.changes().is_empty(), "{line:?}");
        let said = world.err.text() + &world.out.text();
        assert!(said.contains(hint), "{line:?}: {said}");
    }
}

#[tokio::test]
async fn the_pin_is_asked_for_where_the_daemon_wants_it() {
    let mut world = World::new();
    world.pins(&["4071"]);
    let mut is_open = false;
    let locked = move |request: &Request| match request {
        Request::Status => Reply::Status(with_roles()),
        Request::Unlock { .. } => {
            is_open = true;
            Reply::Done
        }
        _ if is_open => Reply::Done,
        _ => refuse("control.locked"),
    };
    let code = world.run(&["web", "move", "laptop"], locked).await;
    assert_eq!(code, 0, "{}", world.err.text());
    let to = Some(label("laptop"));
    let last = world.changes().pop();
    assert_eq!(last, Some(Request::Page(PageAsk::Move { to })));

    let mut world = World::new();
    world.env.inside_claude = true;
    world.pins(&[]);
    let locked = |request: &Request| match request {
        Request::Status => Reply::Status(with_roles()),
        _ => refuse("control.locked"),
    };
    assert_ne!(world.run(&["web", "move", "laptop"], locked).await, 0);
    assert!(world.err.text().contains("control.locked"));
}
