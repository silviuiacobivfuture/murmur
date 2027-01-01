//! Reading on this computer needs no PIN, as in a terminal. The page of a phone asks for it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use eframe::egui::Key;
use support::{State, board, data, look::hides, stage::Stage};

fn locked() -> Stage {
    let mut state: State = data::busy();
    assert!(board::play("way", &mut state.status));
    state.pin = Some("4711".into());
    state.status.pin_set = true;
    Stage::new(Some(state), (1280.0, 800.0))
}

fn is_open(stage: &mut Stage, content: &str) {
    stage.wait_for(content);
    hides(stage, &["This needs the PIN of the room.", "Try again"]);
}

#[test]
fn the_way_of_work_needs_no_pin() {
    let mut stage = locked();
    stage.view("Tasks");
    stage.click("Shop");
    is_open(&mut stage, "The way of a task");
}

#[test]
fn the_search_needs_no_pin() {
    let mut stage = locked();
    stage.ctrl(Key::K);
    stage.write("page");
    stage.click_on("Look for ");
    is_open(&mut stage, "Messages and texts");
}

#[test]
fn the_history_needs_no_pin() {
    let mut stage = locked();
    stage.ctrl(Key::K);
    stage.write("page");
    stage.click_on("Look for ");
    stage.click("What was decided");
    is_open(&mut stage, "Show what was before");
}
