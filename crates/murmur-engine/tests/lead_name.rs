//! Only the lead of a room can be called lead, whichever way leads to a name.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use std::path::Path;

use common::{office::*, *};
use murmur_core::Diagnostic;
use murmur_engine::{Engine, EngineError};

fn enable(
    engine: &mut Engine,
    session: &str,
    name: Option<&str>,
    title: Option<&str>,
    folder: &str,
) -> Result<String, EngineError> {
    let name = name.map(|name| name.parse().unwrap());
    let address = engine.enable_agent(session, name, title, Path::new(folder), 1_000);
    address.map(|address| address.agent.to_string())
}

#[test]
fn nobody_else_gets_the_name() {
    let (mut a, mut b) = pair();
    sync(&mut a.engine, &mut b.engine);
    for engine in [&mut a.engine, &mut b.engine] {
        for name in ["lead", "orchestrator", "1ead"] {
            let refused = enable(engine, "new", Some(name), None, "/src/x").unwrap_err();
            assert_eq!(refused.code(), "agent.name_reserved");
            assert!(refused.fix().contains("api"), "{}", refused.fix());
        }
        // Nothing is half done.
        assert!(engine.address("new").is_err());
        assert_eq!(
            enable(engine, "new", None, None, "/src/lead").unwrap(),
            "agent"
        );
        engine
            .turn("new", true, false, None, Some("Lead"), 1_000)
            .unwrap();
        assert_eq!(engine.address("new").unwrap().agent.as_str(), "agent");
        engine
            .turn("new", true, false, None, Some("Shop"), 1_000)
            .unwrap();
        assert_eq!(engine.address("new").unwrap().agent.as_str(), "shop");
    }
}

#[test]
fn the_lead_may_take_it_and_gives_it_free_with_the_role() {
    let (mut a, mut b) = pair();
    sync(&mut a.engine, &mut b.engine);
    let lead = enable(&mut a.engine, "sa", Some("lead"), None, "/a").unwrap();
    assert_eq!(lead, "lead");
    sync(&mut a.engine, &mut b.engine);
    assert_eq!(b.engine.lead().unwrap().to_string(), "lead@alpha");
    // Once more, as after a restart of its Claude.
    enable(&mut a.engine, "sa", Some("lead"), None, "/a").unwrap();

    a.engine
        .set_lead(&"two@beta".parse().unwrap(), 2_000)
        .unwrap();
    sync(&mut a.engine, &mut b.engine);
    assert_eq!(
        enable(&mut b.engine, "sb", Some("lead"), None, "/b").unwrap(),
        "lead"
    );
    let refused = enable(&mut a.engine, "sx", Some("lead"), None, "/a").unwrap_err();
    assert_eq!(refused.code(), "agent.name_reserved");
}

/// The first agent of a room leads it, so it may choose the name at once.
#[test]
fn the_first_agent_of_a_room_may_be_called_lead() {
    let mut a = machine(1);
    a.engine.found("alpha".parse().unwrap(), 1_000).unwrap();
    let name = enable(&mut a.engine, "sa", Some("lead"), None, "/a").unwrap();
    assert_eq!(name, "lead");
    assert_eq!(a.engine.lead().unwrap().to_string(), "lead@alpha");
}

#[test]
fn a_claude_that_is_started_to_lead_has_role_and_name_at_once() {
    let (mut a, mut b) = pair();
    sync(&mut a.engine, &mut b.engine);
    let new = b.engine.enable_lead("new", "Lead", Path::new("/x"), 2_000);
    assert_eq!(new.unwrap().to_string(), "lead@beta");
    sync(&mut a.engine, &mut b.engine);
    assert_eq!(a.engine.lead().unwrap().to_string(), "lead@beta");
}

#[test]
fn a_guest_cannot_call_an_agent_lead() {
    let (_a, mut b, _c) = office();
    let refused = enable(&mut b.engine, "new", Some("lead"), None, "/x").unwrap_err();
    assert_eq!(refused.code(), "agent.name_reserved");
    let refused = b.engine.enable_lead("new", "Lead", Path::new("/x"), 2_000);
    assert!(refused.is_err() && b.engine.address("new").is_err());
}

#[test]
fn a_name_that_is_taken_says_by_whom() {
    let (mut a, _b) = pair();
    let refused = enable(&mut a.engine, "new", Some("one"), None, "/x").unwrap_err();
    assert_eq!(refused.code(), "agent.name_taken");
    assert_eq!(
        refused.to_string(),
        "The Claude in /a is already called one"
    );
    assert!(refused.fix().contains("one-2"));
}
