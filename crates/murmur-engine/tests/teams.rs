//! Teams, and names that change.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use std::path::Path;

use common::*;
use murmur_core::{Address, Recipient};
use murmur_engine::EngineError;
use murmur_proto::Sender;

#[test]
fn teams_span_machines_and_exclude_the_sender() {
    let (mut a, mut b) = pair();
    let one: Address = "one@alpha".parse().unwrap();
    let two: Address = "two@beta".parse().unwrap();
    for (team, agent) in [("core", &one), ("core", &two), ("docs", &two)] {
        let team = team.parse().unwrap();
        a.engine.set_team(team, agent.clone(), true, 1_000).unwrap();
    }
    sync(&mut a.engine, &mut b.engine);
    assert_eq!(members(&b.engine, "core"), ["one@alpha", "two@beta"]);
    assert_eq!(members(&b.engine, "docs"), ["two@beta"]);

    let core: Recipient = "@core".parse().unwrap();
    let text = || draft("hi".into());
    let by_agent = a
        .engine
        .send(Sender::Agent("one".parse().unwrap()), &core, text(), 1_000)
        .unwrap();
    assert_eq!(by_agent.iter().map(|s| &s.to).collect::<Vec<_>>(), [&two]);
    let by_user = a.engine.send(Sender::User, &core, text(), 1_000).unwrap();
    assert_eq!(by_user.len(), 2);
    let nobody = a
        .engine
        .send(Sender::User, &"@nope".parse().unwrap(), text(), 1_000);
    assert!(matches!(nobody, Err(EngineError::UnknownTeam(_))));
}

#[test]
fn team_changes_converge_and_follow_the_agent() {
    let (mut a, mut b) = pair();
    let two: Address = "two@beta".parse().unwrap();
    let core = || "core".parse().unwrap();
    a.engine.set_team(core(), two.clone(), true, 1_000).unwrap();
    sync(&mut a.engine, &mut b.engine);

    // Concurrent changes: the later one wins on both machines.
    a.engine
        .set_team(core(), two.clone(), false, 2_000)
        .unwrap();
    b.engine
        .set_team(core(), two.clone(), false, 2_500)
        .unwrap();
    b.engine.set_team(core(), two, true, 3_000).unwrap();
    sync(&mut a.engine, &mut b.engine);
    assert_eq!(members(&a.engine, "core"), ["two@beta"]);

    let renamed = Some("critic".parse().unwrap());
    b.engine
        .enable_agent("sb", renamed, None, Path::new("/b"), 4_000)
        .unwrap();
    sync(&mut a.engine, &mut b.engine);
    assert_eq!(members(&a.engine, "core"), ["critic@beta"]);
    b.engine.disable_agent("sb", 5_000).unwrap();
    let mut b = b.restart();
    sync(&mut a.engine, &mut b.engine);
    assert!(a.engine.teams().is_empty() && b.engine.teams().is_empty());
}

#[test]
fn renaming_the_claude_session_renames_the_agent_everywhere() {
    let (mut a, mut b) = pair();
    let core = || "core".parse().unwrap();
    let two: Address = "two@beta".parse().unwrap();
    b.engine.set_team(core(), two, true, 1_000).unwrap();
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
    assert_eq!(members(&a.engine, "core"), ["fix-login-bug@beta"]);
    assert_eq!(b.engine.agents()[0].title, "Fix login bug!");

    // The same or an unusable title changes nothing.
    for title in [title, None, Some(" \n"), Some("修正")] {
        b.engine
            .turn("sb", true, true, Some("x"), title, 3_000)
            .unwrap();
        assert_eq!(b.engine.agents()[0].name.as_str(), "fix-login-bug");
    }
}
