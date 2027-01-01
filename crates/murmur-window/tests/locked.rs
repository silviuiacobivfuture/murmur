//! What needs the PIN says so, and is there by itself once that was given.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use eframe::egui::Key;
use murmur_proto::{Request, TaskAsk};
use support::{
    State, board, data,
    look::{hides, shows},
    stage::Stage,
};

fn locked() -> Stage {
    let mut state: State = data::busy();
    assert!(board::play("way", &mut state.status));
    state.pin = Some("4711".into());
    state.status.pin_set = true;
    Stage::new(Some(state), (1280.0, 800.0))
}

fn opens(stage: &mut Stage, content: &str) {
    stage.wait_for("This needs the PIN of the room.");
    shows(stage, &["Locked", "Unlock"]);
    hides(stage, &["[control.locked]", "Try again", content]);
    let is_asked = |request: &Request| {
        matches!(
            request,
            Request::Find(_) | Request::Task(TaskAsk::Flow { .. })
        )
    };
    assert!(!stage.seen().iter().any(is_asked), "asked while locked");
    stage.reach("Unlock");
    stage.write("4711");
    stage.key(Key::Enter);
    stage.wait_for(content);
    hides(stage, &["This needs the PIN of the room."]);
}

#[test]
fn the_way_of_work_goes_on_after_the_pin() {
    let mut stage = locked();
    stage.view("Tasks");
    stage.click("Shop");
    opens(&mut stage, "The way of a task");
}

#[test]
fn the_search_goes_on_after_the_pin() {
    let mut stage = locked();
    stage.ctrl(Key::K);
    stage.write("page");
    stage.click_on("Look for ");
    opens(&mut stage, "Messages and texts");
}

#[test]
fn the_history_goes_on_after_the_pin() {
    let mut stage = locked();
    stage.ctrl(Key::K);
    stage.write("page");
    stage.click_on("Look for ");
    stage.click("What was decided");
    opens(&mut stage, "Show what was before");
}
