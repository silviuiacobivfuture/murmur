//! Before any agent has joined: nothing may lead to a message that cannot arrive.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use eframe::egui::Key;
use murmur_proto::{PlaneId, ProjectInfo, Request};
use support::{State, data, stage::Stage};

const LARGE: (f32, f32) = (1120.0, 740.0);
const PHONE: (f32, f32) = (420.0, 740.0);

/// Two machines without agents, called desk and studio.
fn nobody() -> State {
    let mut state = data::empty();
    let mut other = data::busy().status.machines.remove(1);
    other.name = "studio".parse().unwrap();
    other.agents.clear();
    state.status.machines.push(other);
    state
}

/// Its last agent has just left it.
fn project(state: &mut State, key: &str) {
    state.status.settings.projects.push(ProjectInfo {
        missing: Vec::new(),
        off: Vec::new(),
        program: None,
        level: murmur_proto::Level::default(),
        id: PlaneId("p9".into()),
        key: key.into(),
        name: key.into(),
        review: None,
        open: 0,
    });
}

fn nothing_sent(stage: &Stage) -> bool {
    let is_send = |request: &Request| matches!(request, Request::Send { .. });
    !stage.seen().iter().any(is_send)
}

/// The button is first. What can be typed stands behind another one.
fn explains(stage: &mut Stage) {
    for part in ["Add a Claude that is open", "Other ways"] {
        assert!(stage.shows(part), "{part}");
    }
    assert!(!stage.shows("Type /murmur in it"));
    stage.click("Other ways");
    for part in [
        "1. Open a terminal there and run claude.",
        "2. Type /murmur in it.",
        "It then appears here.",
        "run murmur plugin install on that machine. Then start claude again",
        "Copy /murmur",
    ] {
        assert!(stage.shows(part), "{part}");
    }
}

#[test]
fn without_agents_each_place_has_the_button() {
    for size in [LARGE, PHONE] {
        let mut stage = Stage::new(Some(nobody()), size);
        stage.ctrl(Key::Num6);
        assert!(stage.shows("No agent has joined yet."));
        stage.reach("New agent on desk");
        stage.wait_for("Set a PIN");
        let mut stage = Stage::new(Some(nobody()), size);
        stage.ctrl(Key::Num2);
        assert!(stage.shows("No agent has joined yet"));
        explains(&mut stage);
        let mut stage = Stage::new(Some(nobody()), size);
        stage.ctrl(Key::N);
        assert!(stage.shows("No agent has joined yet"));
        explains(&mut stage);
    }
}

#[test]
fn a_machine_that_is_offline_says_so_and_offers_another_one() {
    let mut state = nobody();
    state.status.machines[1].online = false;
    let mut stage = Stage::new(Some(state), LARGE);
    stage.ctrl(Key::N);
    stage.write("studio");
    assert!(stage.shows("studio is offline. Turn it on."));
    stage.reach("Start one on desk");
    stage.wait_for("Set a PIN");
}

#[test]
fn the_name_of_a_machine_is_never_taken_for_a_group() {
    for typed in ["@studio", "studio", "STU"] {
        let mut stage = Stage::new(Some(nobody()), LARGE);
        stage.ctrl(Key::N);
        stage.write(typed);
        assert!(stage.shows("No agent has joined on studio"), "{typed}");
        explains(&mut stage);
        stage.key(Key::Enter);
        assert!(!stage.shows("Write to"), "{typed}");
        assert!(stage.shows("New message"), "the search stays open");
    }
}

#[test]
fn a_machine_is_named_too_when_others_have_agents() {
    let mut state = data::busy();
    state
        .status
        .machines
        .extend(nobody().status.machines.pop().map(|mut machine| {
            machine.id.0[0] ^= 0xff;
            machine
        }));
    let mut stage = Stage::new(Some(state), LARGE);
    stage.ctrl(Key::Num2);
    stage.ctrl(Key::F);
    stage.write("@studio");
    assert!(stage.shows("No agent has joined on studio"));
    explains(&mut stage);
}

#[test]
fn an_unknown_group_is_not_offered() {
    let mut stage = Stage::new(Some(data::busy()), LARGE);
    stage.ctrl(Key::N);
    stage.write("@nobody");
    assert!(stage.shows("Nobody here has this name."));
    stage.key(Key::Enter);
    assert!(!stage.shows("Write to @nobody"));
}

#[test]
fn nothing_can_be_sent_to_a_group_without_agents() {
    let mut state = nobody();
    project(&mut state, "WEB");
    let mut stage = Stage::new(Some(state), LARGE);
    stage.ctrl(Key::N);
    stage.write("@web");
    stage.key(Key::Enter);
    assert!(stage.shows("Write to 0 agents"));
    assert!(stage.shows("No agent gets this now"));
    stage.write("Hello");
    stage.key(Key::Enter);
    assert!(stage.holds("Hello"));
    assert!(nothing_sent(&stage));
}
