//! Before any agent has joined: nothing may lead to a message that cannot arrive.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use eframe::egui::Key;
use murmur_proto::{Request, TeamInfo};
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

fn team(state: &mut State, name: &str) {
    state.status.teams.push(TeamInfo {
        name: name.parse().unwrap(),
        members: Vec::new(),
        settings: None,
    });
}

fn nothing_sent(stage: &Stage) -> bool {
    let is_send = |request: &Request| matches!(request, Request::Send { .. });
    !stage.seen().iter().any(is_send)
}

fn explains(stage: &Stage) {
    for part in [
        "1. Open a terminal and run `claude`.",
        "2. Type /murmur in it.",
        "It then appears here.",
        "run `murmur plugin install` on that machine first",
        "Copy /murmur",
    ] {
        assert!(stage.shows(part), "{part}");
    }
}

#[test]
fn without_agents_both_lists_say_how_one_joins() {
    for size in [LARGE, PHONE] {
        let mut stage = Stage::new(Some(nobody()), size);
        stage.ctrl(Key::Num2);
        assert!(stage.shows("No agent has joined yet. Open a terminal on that machine"));
        stage.ctrl(Key::Num3);
        assert!(stage.shows("No agent has joined yet"));
        explains(&stage);
        let mut stage = Stage::new(Some(nobody()), size);
        stage.ctrl(Key::N);
        assert!(stage.shows("On the machine where it should work:"));
        explains(&stage);
    }
}

#[test]
fn the_name_of_a_machine_is_never_taken_for_a_team() {
    for typed in ["@studio", "studio", "STU"] {
        let mut stage = Stage::new(Some(nobody()), LARGE);
        stage.ctrl(Key::N);
        stage.write(typed);
        assert!(stage.shows("No agent has joined on studio"), "{typed}");
        explains(&stage);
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
    stage.ctrl(Key::Num3);
    stage.ctrl(Key::F);
    stage.write("@studio");
    assert!(stage.shows("No agent has joined on studio"));
    explains(&stage);
}

#[test]
fn an_unknown_team_is_not_offered() {
    let mut stage = Stage::new(Some(data::busy()), LARGE);
    stage.ctrl(Key::N);
    stage.write("@nobody");
    assert!(stage.shows("No agent or team has this name."));
    stage.key(Key::Enter);
    assert!(!stage.shows("Write to @nobody"));
}

#[test]
fn nothing_can_be_sent_to_a_team_without_agents() {
    let mut state = nobody();
    team(&mut state, "crew");
    let mut stage = Stage::new(Some(state), LARGE);
    stage.ctrl(Key::N);
    stage.write("@crew");
    stage.key(Key::Enter);
    assert!(stage.shows("Write to @crew"));
    assert!(stage.shows("No agent is in this team yet"));
    assert!(stage.shows("You can write to it once an agent is in this team"));
    stage.write("Hello");
    stage.key(Key::Enter);
    assert!(stage.holds("Hello"));
    assert!(nothing_sent(&stage));
}
