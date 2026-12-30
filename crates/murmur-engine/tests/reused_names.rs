//! An agent got another name, and somebody new takes the old one. What is said about
//! the new one is not about the former one.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use common::{
    changes::{include, room, why, work, yes},
    office::enable,
    *,
};
use murmur_core::Policy::Auto;
use murmur_engine::Engine;

/// Its project, and whether the setting of the room counts for it.
fn of(engine: &Engine, name: &str) -> (Option<String>, bool) {
    let mut agents = engine.room_settings().agents.into_iter();
    let found = agents.find(|one| one.agent.to_string() == format!("{name}@alpha"));
    let found = found.unwrap();
    (found.project, found.counts)
}

/// `one` became `web`, and another Claude is `api` now, as `web` was before.
fn reused(engine: &mut Engine) {
    enable(engine, "s1", "api");
    let web = Some("web".parse().unwrap());
    engine
        .rename_agent(&"api@alpha".parse().unwrap(), web, 1_000)
        .unwrap();
    yes(engine, work("web@alpha", Some("SHOP")));
    enable(engine, "s2", "api");
}

#[test]
fn a_project_goes_to_whoever_has_the_name_now() {
    let (mut a, mut b) = pair();
    let shop = || Some("SHOP".to_owned());
    reused(&mut a.engine);
    yes(&mut a.engine, work("api@alpha", Some("DOCS")));
    yes(&mut a.engine, room(Some(Auto)));
    sync(&mut a.engine, &mut b.engine);
    b.engine.set_remote_agents(a.engine.id(), a.engine.agents());
    for engine in [&a.engine, &b.engine] {
        assert_eq!(of(engine, "web"), (shop(), true));
        assert_eq!(of(engine, "api"), (Some("DOCS".into()), true));
    }
    // It leaves with what is its own.
    a.engine.disable_agent("s2", 2_000).unwrap();
    assert_eq!(of(&a.engine, "web"), (shop(), true));
}

#[test]
fn a_yes_to_somebody_new_lets_nobody_else_pass() {
    let (mut a, _b) = pair();
    let engine = &mut a.engine;
    yes(engine, room(Some(Auto)));
    reused(engine);
    let before = why(engine, "one@alpha", "web@alpha");
    yes(engine, include("api@alpha"));
    assert_eq!(why(engine, "one@alpha", "web@alpha"), before);
    assert_eq!(why(engine, "one@alpha", "api@alpha"), "auto room");
}
