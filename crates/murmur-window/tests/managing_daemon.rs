//! Rooms, names and conversations with a whole daemon behind the window.
// The daemon needs a Unix socket or a named pipe.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use std::time::{Duration, Instant};

use eframe::egui::{Key, Modifiers};
use murmur_proto::{Request, Sender, Status};
use support::{
    look::{enabled, shows},
    real::{PASSWORD, Real},
    stage::Stage,
};

fn fill(stage: &mut Stage, name: &str, text: &str) {
    stage.reach(name);
    stage.press(Modifiers::COMMAND, Key::A);
    stage.write(text);
}

/// Waits for the daemon to have it, and for the window to show it.
fn until(real: &mut Real, what: &str, is_so: impl Fn(&Status) -> bool) {
    let end = Instant::now() + Duration::from_secs(30);
    while Instant::now() < end {
        let is_done = is_so(&real.status());
        real.stage.settle();
        if is_done {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    panic!("never: {what}");
}

fn is_called(status: &Status, name: &str) -> bool {
    status
        .room
        .as_ref()
        .is_some_and(|room| room.as_str() == name)
}

fn create(real: &mut Real, name: &str) {
    let stage = &mut real.stage;
    fill(stage, "Name of the room", name);
    // It is known from the first room on.
    if stage.shows("Name of this machine") {
        fill(stage, "Name of this machine", "desk");
    }
    // And so is the password.
    if stage.shows("New murmur password") {
        fill(stage, "New murmur password", PASSWORD);
        fill(stage, "The same again", PASSWORD);
    }
    assert!(enabled(stage, "Create"));
    stage.click("Create");
}

/// A new room asks which agents take part.
fn adds_nobody(real: &mut Real) {
    real.stage.wait_for("Add agents to the room");
    // The button moves once the list is there.
    real.stage.wait_for("No Claude session is open");
    real.stage.settle();
    real.stage.click("Not now");
}

#[test]
fn rooms_are_created_renamed_and_left() {
    let mut real = Real::start();
    real.stage.wait_for("Create a room");
    real.stage.click("Create a room");
    create(&mut real, "home");
    until(&mut real, "home exists", |status| is_called(status, "home"));
    adds_nobody(&mut real);
    real.stage.wait_until_connected();

    let stage = &mut real.stage;
    stage.view("Rooms");
    stage.reach("New room");
    create(&mut real, "client");
    adds_nobody(&mut real);
    real.stage.wait_for("client");
    until(&mut real, "two rooms", |status| status.rooms.len() == 2);

    let stage = &mut real.stage;
    stage.view("Rooms");
    stage.reach("Open client");
    stage.reach("Name and leaving");
    stage.reach("Edit Name");
    stage.press(Modifiers::COMMAND, Key::A);
    stage.write("studio");
    stage.click("Save");
    until(&mut real, "the new name", |status| {
        status
            .rooms
            .iter()
            .any(|room| room.name.as_str() == "studio")
    });

    // Nobody else is in it.
    let stage = &mut real.stage;
    stage.wait_for("Leave this room");
    stage.reach("Leave this room");
    shows(stage, &["all of it is lost"]);
    stage.reach("Type studio");
    stage.write("studio");
    stage.click("Leave the room");
    until(&mut real, "one room", |status| {
        status
            .rooms
            .iter()
            .all(|room| room.name.as_str() != "studio")
    });
    real.stage.wait_until_connected();
    assert!(is_called(&real.status(), "home"));
    assert!(!real.stage.shows("Try again"));
}

/// Two agents, in a room without a PIN.
fn with_agents() -> Real {
    let mut real = Real::start();
    real.create("home");
    real.enable("sa", "one");
    real.enable("sb", "two");
    real.stage.wait_until_connected();
    real
}

#[test]
fn a_conversation_is_taken_out_and_comes_back() {
    let mut real = with_agents();
    real.ask(Request::Send {
        from: Sender::User,
        to: "two@desk".parse().unwrap(),
        text: "Hello two".into(),
        files: Vec::new(),
        reply_to: None,
        why: String::new(),
        next: String::new(),
        together: false,
    });
    let stage = &mut real.stage;
    stage.view("Messages");
    stage.wait_for("Hello two");
    stage.reach("More for ");
    stage.reach("Remove conversation");
    stage.wait_for("Removed the conversation with");
    until(&mut real, "it is gone", |status| {
        status.removed_talks.len() == 1
    });
    real.stage.reach("Undo");
    until(&mut real, "it is back", |status| {
        status.removed_talks.is_empty()
    });
}

#[test]
fn an_agent_is_renamed() {
    let mut real = with_agents();
    let stage = &mut real.stage;
    stage.machine("desk");
    // The first values move what is below them.
    stage.wait_for("Check and repair");
    stage.reach("Open one, ");
    stage.act("More for one@", "Rename");
    stage.press(Modifiers::COMMAND, Key::A);
    stage.write("api");
    stage.click("Rename");
    until(&mut real, "the agent's name", |status| {
        let mut agents = status.machines.iter().flat_map(|machine| &machine.agents);
        agents.any(|agent| agent.name.as_str() == "api")
    });
}

/// The login shows that it is the Human, so a room without a PIN needs none for it.
#[test]
fn more_freedom_needs_only_the_login() {
    let mut real = with_agents();
    let stage = &mut real.stage;
    stage.machine("desk");
    // The first values move what is below them.
    stage.wait_for("Check and repair");
    stage.pick("Receive policy for desk", "Auto");
    until(&mut real, "it passes", |status| {
        let mut agents = status.machines.iter().flat_map(|machine| &machine.agents);
        !status.pin_set && agents.all(|agent| agent.policy.policy == murmur_core::Policy::Auto)
    });
}
