//! Messages to all or to a project, and names that change.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use common::{
    changes::{ask, room, work, yes},
    office::enable,
    *,
};
use murmur_core::Policy;
use murmur_engine::{Engine, EngineError};
use murmur_proto::{Author, Event, Sender};

/// Hands an agent everything that is ready, and returns the texts.
fn read(engine: &mut Engine, session: &str) -> Vec<String> {
    let items = engine.ready(session, false).unwrap();
    let ids: Vec<_> = items.iter().map(|item| item.id).collect();
    engine.delivered(session, &ids, 1_000).unwrap();
    let text = |event| match event {
        Event::Message(message) => message.text,
        other => panic!("unexpected {other:?}"),
    };
    items.into_iter().map(|item| text(item.event)).collect()
}

#[test]
fn groups_span_machines_and_exclude_the_sender() {
    let (mut a, mut b) = pair();
    enable(&mut b.engine, "sc", "eye");
    sync(&mut a.engine, &mut b.engine);
    a.engine.set_remote_agents(b.engine.id(), b.engine.agents());
    b.engine.set_remote_agents(a.engine.id(), a.engine.agents());
    for (agent, key) in [
        ("one@alpha", "SHOP"),
        ("two@beta", "SHOP"),
        ("eye@beta", "DOCS"),
    ] {
        yes(&mut a.engine, work(agent, Some(key)));
    }
    sync(&mut a.engine, &mut b.engine);
    assert_eq!(members(&b.engine, "shop"), ["one@alpha", "two@beta"]);
    assert_eq!(members(&b.engine, "docs"), ["eye@beta"]);

    let mut to = |from: Sender, group: &str| {
        let sent = a
            .engine
            .send(from, &group.parse().unwrap(), draft("hi".into()), 1_000);
        let mut to: Vec<_> = sent?.iter().map(|one| one.to.to_string()).collect();
        to.sort();
        Ok::<_, EngineError>(to)
    };
    let one = || Sender::Agent("one".parse().unwrap());
    assert_eq!(to(one(), "@shop").unwrap(), ["two@beta"]);
    assert_eq!(
        to(Sender::User, "@shop").unwrap(),
        ["one@alpha", "two@beta"]
    );
    assert_eq!(to(one(), "@all").unwrap(), ["eye@beta", "two@beta"]);
    let nobody = to(Sender::User, "@nope");
    assert!(matches!(nobody, Err(EngineError::UnknownGroup(_))));
}

/// Otherwise nobody could tell what `@all` or `@shop` means.
#[test]
fn the_projects_of_agents_converge() {
    let (mut a, mut b) = pair();
    sync(&mut a.engine, &mut b.engine);
    a.engine.set_remote_agents(b.engine.id(), b.engine.agents());
    yes(&mut a.engine, work("two@beta", Some("SHOP")));
    // At the same time: the later one wins on both machines.
    yes(&mut b.engine, work("two@beta", Some("DOCS")));
    yes(&mut b.engine, work("two@beta", None));
    yes(&mut b.engine, work("two@beta", Some("DOCS")));
    sync(&mut a.engine, &mut b.engine);
    let found = |engine: &Engine| (members(engine, "shop"), members(engine, "docs"));
    assert_eq!(found(&a.engine), found(&b.engine));
    b.engine.disable_agent("sb", 5_000).unwrap();
    let mut b = b.restart();
    sync(&mut a.engine, &mut b.engine);
    for engine in [&a.engine, &b.engine] {
        assert!(engine.room_settings().projects.is_empty());
    }
}

#[test]
fn renaming_the_claude_session_renames_the_agent_everywhere() {
    let (mut a, mut b) = pair();
    sync(&mut a.engine, &mut b.engine);
    yes(&mut b.engine, work("two@beta", Some("SHOP")));
    let before = send(&mut a.engine, None, "two@beta");

    let title = Some("Fix login bug!");
    b.engine
        .turn("sb", true, true, Some("x"), title, 2_000)
        .unwrap();
    // Sent before the rename, but arriving after it.
    sync(&mut a.engine, &mut b.engine);
    let after = send(&mut a.engine, None, "fix-login-bug@beta");
    sync(&mut a.engine, &mut b.engine);
    let mut b = b.restart();
    let ready = b.engine.ready("sb", false).unwrap();
    let ids: Vec<_> = ready.iter().map(|item| item.id).collect();
    assert_eq!(ids, [before, after]);
    assert_eq!(members(&a.engine, "shop"), ["fix-login-bug@beta"]);
    assert_eq!(b.engine.agents()[0].title, "Fix login bug!");

    // The same or an unusable title changes nothing.
    for title in [title, None, Some(" \n"), Some("修正")] {
        b.engine
            .turn("sb", true, true, Some("x"), title, 3_000)
            .unwrap();
        assert_eq!(b.engine.agents()[0].name.as_str(), "fix-login-bug");
    }
}

#[test]
fn the_agent_that_asked_for_a_change_hears_why_not() {
    let (mut a, mut b) = pair();
    let wish = |engine: &mut Engine| {
        let by = Author::Agent("one".parse().unwrap());
        ask(engine, by, room(Some(Policy::Auto))).unwrap()
    };
    let asked = wish(&mut a.engine);
    sync(&mut a.engine, &mut b.engine);
    // From the other machine, as the Human says it there.
    b.engine
        .refuse_change(asked, " Not before Monday ", 1_000)
        .unwrap();
    sync(&mut a.engine, &mut b.engine);
    assert!(a.engine.changes().is_empty());
    let told = read(&mut a.engine, "sa");
    assert_eq!(
        told,
        ["I said no to the change that you asked for (\u{201c}because\u{201d}). Not before Monday"]
    );
    // Nobody else hears it, and a second no says nothing more.
    assert!(read(&mut b.engine, "sb").is_empty());
    assert!(b.engine.refuse_change(asked, "Again", 1_000).is_err());
    sync(&mut a.engine, &mut b.engine);
    assert!(read(&mut a.engine, "sa").is_empty());
}

#[test]
fn a_no_without_words_or_to_the_human_tells_nobody() {
    let (mut a, _) = pair();
    let by = Author::Agent("one".parse().unwrap());
    let change = room(Some(Policy::Auto));
    let asked = ask(&mut a.engine, by, change.clone()).unwrap();
    a.engine.refuse_change(asked, "  ", 1_000).unwrap();
    let own = ask(&mut a.engine, Author::Human, change).unwrap();
    a.engine.refuse_change(own, "For nobody", 1_000).unwrap();
    assert!(a.engine.changes().is_empty());
    assert!(read(&mut a.engine, "sa").is_empty());
}
