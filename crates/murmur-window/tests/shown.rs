//! All that the Human has to see is there. The list is in `shown.txt`, and the page
//! is held to the same one.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use eframe::egui::Key;
use murmur_core::PolicySource;
use murmur_proto::Lack;
use support::{board, chat, managed, own, people, settings, stage::Stage};

const LIST: &str = include_str!("shown.txt");

/// Tall enough for a whole page.
fn stage() -> Stage {
    let mut state = people::shared();
    assert!(board::play("tasks", &mut state.status));
    managed::managed(&mut state.status);
    settings::own_only(&mut state.status);
    state.status.settings.lacks = vec![Lack::Lead];
    state.status.settings.agents[1].counts = false;
    state.rounds = 1;
    own::worries(&mut state.status, 1_900_000_000_000);
    let mut machines = state.status.machines.iter_mut();
    let own = machines.find(|one| one.name.as_str() == "build-box");
    let own = own.unwrap();
    own.online = false;
    for agent in &mut own.agents {
        agent.policy.source = PolicySource::Default;
    }
    Stage::new(Some(state), (1280.0, 6_000.0))
}

fn texts(screen: &str) -> Vec<&'static str> {
    let lines = LIST.lines().filter(|line| !line.starts_with('#'));
    let lines = lines.map(|line| line.split_once(" | ").expect(line));
    let texts = lines.filter(|(name, _)| *name == screen);
    texts.map(|(_, text)| text).collect()
}

fn open(stage: &mut Stage, screen: &str) {
    match screen {
        "home" => stage.view("Inbox"),
        "room" => {
            stage.room("home");
            stage.click("What is this?");
        }
        "rooms" => stage.view("Rooms"),
        "agent" => {
            stage.open_work("api-refactor@desk");
            stage.click("Its settings");
        }
        "tasks" => stage.view("Tasks"),
        "task" => {
            stage.view("Tasks");
            stage.click_on("SHOP-9, ");
            stage.wait_for("What happened");
        }
        "machines" => stage.view("Machines"),
        "machine" => stage.machine("build-box"),
        "settings" => stage.view("Settings"),
        "talk" | "stopped" => {
            stage.ctrl(Key::N);
            stage.write(chat::WITH);
            stage.key(Key::Enter);
        }
        other => panic!("no screen is called {other}"),
    }
    stage.settle();
}

#[test]
fn the_window_shows_all_of_the_list() {
    let mut missing = Vec::new();
    for screen in [
        "home", "rooms", "room", "agent", "tasks", "task", "machines", "machine", "settings",
        "talk", "stopped",
    ] {
        let texts = texts(screen);
        assert!(!texts.is_empty(), "{screen}");
        let mut stage = match screen {
            "talk" => Stage::new(Some(chat::chat()), (1280.0, 6_000.0)),
            "stopped" => Stage::new(Some(chat::stopped()), (1280.0, 6_000.0)),
            _ => stage(),
        };
        open(&mut stage, screen);
        let mut absent: Vec<_> = texts
            .into_iter()
            .filter(|text| !stage.shows(text))
            .collect();
        // The settings show one tab at a time.
        if screen == "settings" {
            for tab in ["Notifications", "Access", "Agents", "Tasks", "This machine"] {
                stage.setting(tab);
                absent.retain(|text| !stage.shows(text));
            }
        }
        missing.extend(absent.iter().map(|text| format!("{screen} | {text}")));
    }
    assert!(missing.is_empty(), "{missing:#?}");
}
