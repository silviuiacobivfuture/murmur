//! `murmur room level` and `murmur room check`.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use murmur_proto::{
    Check, Failure, FlowRules, Level, Preset, ProjectLevel, ProjectLevels, Reply, Request, Status,
    TaskAsk,
};

fn locked() -> Reply {
    Reply::Failed(Failure {
        code: "control.locked".into(),
        message: "only the Human can do that".into(),
        why: "the room has a PIN".into(),
        fix: "enter it".into(),
    })
}

/// Answers as the daemon does, and wants the PIN for what is looser.
fn answers(state: Status, is_locked: bool) -> impl FnMut(&Request) -> Reply {
    let mut is_locked = is_locked;
    let mut others = careful(state.clone());
    move |request| match request {
        Request::Task(TaskAsk::Levels { set, program, .. }) => {
            if is_locked && program.is_some() {
                return locked();
            }
            let level = set.clone().unwrap_or_else(|| Level::of(Preset::Normal));
            if is_locked && level.is_looser_than(&Level::of(Preset::Normal)) {
                return locked();
            }
            let one = &state.settings.projects[0];
            let projects = vec![ProjectLevel {
                program: program.clone().filter(|typed| !typed.is_empty()),
                id: one.id.clone(),
                project: one.key.clone(),
                name: one.name.clone(),
                rules: FlowRules::new(&level, state.settings.finisher, false),
                level,
            }];
            Reply::Levels(ProjectLevels { projects })
        }
        Request::Unlock { .. } => {
            is_locked = false;
            Reply::Done
        }
        other => others(other),
    }
}

fn sent(world: &World) -> Vec<Option<Level>> {
    let asks = world
        .changes()
        .into_iter()
        .filter_map(|request| match request {
            Request::Task(TaskAsk::Levels { set, .. }) => Some(set),
            _ => None,
        });
    asks.collect()
}

#[tokio::test]
async fn it_shows_the_level_and_every_check() {
    let mut world = World::new();
    let code = world
        .run(&["room", "level"], answers(with_tasks(), false))
        .await;
    assert_eq!(code, 0, "{}", world.err.text());
    let text = world.out.text();
    for part in [
        "SHOP  Normal",
        "The reviewer tries each point and says what it saw.",
        "on   Proof for each point",
        "off  You finish every task",
    ] {
        assert!(text.contains(part), "{part}: {text}");
    }
    let mut world = World::new();
    world
        .run(&["room", "level", "--json"], answers(with_tasks(), false))
        .await;
    let json: serde_json::Value = serde_json::from_str(&world.out.text()).unwrap();
    assert_eq!(json["projects"][0]["level"]["preset"], "normal");
    assert_eq!(json["projects"][0]["rules"]["checks"][0]["check"], "ready");
}

#[tokio::test]
async fn to_check_less_asks_for_the_pin() {
    let mut world = World::new();
    world.person(&[]);
    world.pins(&["482915"]);
    let line = ["room", "level", "shop", "off"];
    assert_eq!(world.run(&line, answers(with_tasks(), true)).await, 0);
    let off = Some(Level::of(Preset::Off));
    assert_eq!(sent(&world), [off.clone(), off]);
    let text = world.out.text();
    assert!(text.contains("Agents work freely"), "{text}");
    assert!(!text.contains("Review by another agent"), "{text}");

    // Nobody is there who could type it.
    let mut world = World::new();
    assert_ne!(world.run(&line, answers(with_tasks(), true)).await, 0);
}

#[tokio::test]
async fn one_check_makes_the_choice_your_own() {
    let mut world = World::new();
    let line = ["room", "check", "SHOP", "you-finish", "on"];
    assert_eq!(world.run(&line, answers(with_tasks(), false)).await, 0);
    let before = with_tasks().settings.projects[0].level.clone();
    assert_eq!(sent(&world), [Some(before.with(Check::YouFinish, true))]);
    let mut world = World::new();
    let line = ["room", "level", "NOPE", "strict"];
    assert_eq!(world.run(&line, answers(with_tasks(), false)).await, 2);
    assert!(sent(&world).is_empty());
}

#[tokio::test]
async fn the_command_before_the_end_is_shown_set_and_taken_away() {
    let run = |line: &'static [&'static str]| async move {
        let mut world = World::new();
        world.person(&[]);
        world.pins(&["482915"]);
        let code = world.run(line, answers(with_tasks(), true)).await;
        let programs = world
            .changes()
            .into_iter()
            .filter_map(|request| match request {
                Request::Task(TaskAsk::Levels { set, program, .. }) => Some((set, program)),
                _ => None,
            });
        let programs = programs.collect::<Vec<_>>().pop();
        (code, world.out.text() + &world.err.text(), programs)
    };
    let (code, text, _) = run(&["room", "program", "SHOP"]).await;
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("murmur room program"), "{text}");
    let (code, text, asked) = run(&["room", "program", "SHOP", "make check"]).await;
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("agents run: make check"), "{text}");
    assert_eq!(asked, Some((None, Some("make check".into()))));
    let (code, text, asked) = run(&["room", "program", "SHOP", "--none"]).await;
    assert_eq!(code, 0, "{text}");
    assert_eq!(asked, Some((None, Some(String::new()))));
}
