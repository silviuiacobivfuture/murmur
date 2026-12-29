//! What a changed murmur of another Human, or somebody in Plane, can try against
//! what the Human of this room decided.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use common::{forged::claim, office::*, teams::*, *};
use murmur_core::{Label, Policy::*};
use murmur_engine::Engine;
use murmur_proto::{Author, Event, TeamPatch};

fn name(text: &str) -> Label {
    text.parse().unwrap()
}

/// `one@alpha` and `three@gamma` of the owner are in @crew, which asks, although
/// alpha lets everything pass. Bo has beta.
fn strict() -> (Machine, Machine, Machine) {
    let (mut a, b, c) = office();
    a.engine.set_remote_agents(c.engine.id(), c.engine.agents());
    for agent in ["one@alpha", "three@gamma"] {
        let agent = agent.parse().unwrap();
        a.engine.set_team(name("crew"), agent, true, 1_000).unwrap();
    }
    yes(&mut a.engine, on("alpha", Some(Auto)));
    yes(&mut a.engine, team("crew", Some(Ask)));
    assert_eq!(why(&a.engine, "three@gamma", "one@alpha"), "ask team crew");
    (a, b, c)
}

fn rename(engine: &mut Engine, from: &str, to: &str, now: u64) {
    let patch = TeamPatch {
        name: Some(name(to)),
        ..TeamPatch::default()
    };
    engine
        .set_team_fields(Author::Human, name(from), patch, now)
        .unwrap();
}

fn joins(team: &str) -> Event {
    Event::TeamChanged {
        team: name(team),
        machine: key(2).id(),
        agent: name("two"),
        member: true,
    }
}

/// Its entry claims to be older than the rename, so the name seemed to be taken, and
/// the team lost all that the Human had set for it.
#[test]
fn a_guest_does_not_strip_a_team_by_taking_its_new_name_first() {
    let (mut a, _b, _c) = strict();
    rename(&mut a.engine, "crew", "store", 2_000);
    assert_eq!(why(&a.engine, "three@gamma", "one@alpha"), "ask team store");
    claim(&mut a.engine, 2, 500, &joins("store"));
    assert_eq!(why(&a.engine, "three@gamma", "one@alpha"), "ask team store");
    assert_eq!(members(&a.engine, "store"), ["one@alpha", "three@gamma"]);
    assert!(members(&a.engine, "crew").is_empty());
}

/// Another machine of the Human did not hear of the rename when they said yes there.
#[test]
fn a_guest_does_not_catch_a_yes_with_the_old_name_of_a_team() {
    let (mut a, mut b, mut c) = strict();
    talk(&mut a.engine, &mut c.engine);
    c.engine.set_remote_agents(a.engine.id(), a.engine.agents());
    rename(&mut a.engine, "crew", "store", 2_000);
    claim(&mut a.engine, 2, 2_500, &joins("crew"));
    let change = c.engine.meant(team("crew", Some(Block))).unwrap();
    let id = c
        .engine
        .ask_change(Author::Human, change.clone(), "", 3_000)
        .unwrap();
    let seen = c.engine.outcome(&change).unwrap().seen;
    c.engine.answer_change(id, true, &seen, 3_000).unwrap();
    talk(&mut a.engine, &mut c.engine);
    assert_eq!(
        why(&a.engine, "three@gamma", "one@alpha"),
        "block team store"
    );
    let _ = &mut b;
}

/// No other agent is there yet, but every later one could write to it.
#[test]
fn a_setting_that_ends_loosens_also_for_agents_that_come_later() {
    let mut a = machine(1);
    a.engine.found(name("alpha"), 1_000).unwrap();
    enable(&mut a.engine, "sa", "one");
    yes(&mut a.engine, on("alpha", Some(Auto)));
    yes(&mut a.engine, agent("one@alpha", Some(Ask)));
    let ends = outcome(&a.engine, agent("one@alpha", None));
    assert!(ends.loosens, "{ends:?}");
    // Ending the setting of the machine leaves the default, which asks.
    assert!(!outcome(&a.engine, on("alpha", None)).loosens);
}
