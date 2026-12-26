//! `murmur fix`: what it repairs, and what it leaves to the Human.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{World, daemon, healthy, label, ran, status};
use murmur_proto::{FoundSession, Reply, Request};

#[tokio::test]
async fn it_adds_the_plugin_and_names_the_computer_that_is_away() {
    let mut world = World::new();
    world.env.has_plugin = false;
    world.person(&["y"]);
    let code = world.run(&["fix"], daemon(status(), vec![])).await;
    assert_eq!(code, 0, "{}", world.err.text());
    let commands = world.commands.lock().unwrap().join("\n");
    assert!(
        commands.contains("/opt/murmur plugin install"),
        "{commands}"
    );
    let text = world.out.text();
    assert!(
        text.contains("On laptop: murmur cannot reach it."),
        "{text}"
    );
    assert!(text.contains("run `murmur fix`"), "{text}");
}

#[tokio::test]
async fn it_says_when_nothing_is_left() {
    let mut world = World::new();
    let mut state = status();
    state.machines[1].online = true;
    world.person(&[]);
    let code = world.run(&["fix"], daemon(state, vec![])).await;
    assert_eq!(code, 0, "{}", world.err.text());
    assert!(world.out.text().contains("Everything works."));
    assert!(world.prompts.lock().unwrap().is_empty());
}

#[tokio::test]
async fn two_sessions_made_by_mistake_are_explained() {
    let mut state = status();
    state.machines.truncate(1);
    state.machines[0].agents.clear();
    let other = FoundSession {
        id: [9; 16],
        name: label("office"),
        machine: label("mini"),
        address: "100.64.0.9:47800".parse().unwrap(),
    };
    for (sessions, says) in [
        (vec![other], "murmur join office"),
        (vec![], "this one is alone in its session"),
    ] {
        let mut world = World::new();
        world.person(&[]);
        let state = state.clone();
        let answers = move |request: &Request| match request {
            Request::FindSessions => Reply::Sessions {
                sessions: sessions.clone(),
                silent: vec![],
            },
            _ => Reply::Status(state.clone()),
        };
        world.run(&["fix"], answers).await;
        let text = world.out.text();
        assert!(text.contains(says), "{text}");
        assert!(text.contains("type /murmur in it"), "{text}");
    }
}

#[tokio::test]
async fn what_was_refused_stays_on_the_list() {
    let mut world = World::new();
    world.system(|line| match line {
        l if l.contains("debug prefs") => ran(true, r#"{"ShieldsUp":true}"#),
        other => healthy(other),
    });
    world.person(&["n"]);
    world.run(&["fix"], daemon(status(), vec![])).await;
    let text = world.out.text();
    assert!(text.contains("1. On this computer:"), "{text}");
    assert!(text.contains("answer yes"), "{text}");
}
