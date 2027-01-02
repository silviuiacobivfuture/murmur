//! What failed by itself, and what machines warn of, above every view.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use egui_kittest::kittest::Queryable;
use support::{
    cards, data,
    look::{hides, shows},
    stage::Stage,
    warns::{FAILED, disk, fail, hot, memory, warn},
};

const WIDE: (f32, f32) = (1280.0, 900.0);
const NARROW: (f32, f32) = (320.0, 700.0);
const DISK: &str = "The disk / on desk is almost full";
const MEMORY: &str = "laptop has almost no memory left";

fn stage(size: (f32, f32)) -> Stage {
    let mut stage = Stage::new(Some(cards::quiet()), size);
    stage.view("Agents");
    stage
}

fn is_whole(stage: &Stage, words: &str) {
    let place = stage.window.get_by_label(words).rect();
    let window = stage.window.ctx.content_rect();
    assert!(window.contains_rect(place), "{words} at {place}");
}

/// A button without room for its word is three dots.
fn is_a_word(stage: &Stage, button: &str) {
    is_whole(stage, button);
    let wide = stage.window.get_by_label(button).rect().width();
    assert!(wide > 60.0, "{button}: {wide}");
}

#[test]
fn what_failed_says_what_and_how_to_fix_it() {
    for size in [WIDE, NARROW] {
        let mut stage = stage(size);
        fail(&mut stage, "the folder is gone");
        hides(&stage, &["A background task failed"]);
        is_whole(&stage, FAILED);
        is_a_word(&stage, &format!("Show details: {FAILED}"));
        is_whole(
            &stage,
            "Choose another folder in Settings, then send the file again",
        );
        stage.click(&format!("Show details: {FAILED}"));
        shows(&stage, &["the folder is gone", "files.not_saved"]);
        stage.click("Dismiss");
        hides(&stage, &["could not be saved"]);
    }
}

#[test]
fn without_more_to_tell_there_are_no_details() {
    let mut stage = stage(WIDE);
    fail(&mut stage, "");
    hides(&stage, &["Show details"]);
    stage.click(&format!("Dismiss: {FAILED}"));
    hides(&stage, &["could not be saved"]);
}

#[test]
fn a_warning_leads_to_its_machine() {
    for size in [WIDE, NARROW] {
        let mut stage = stage(size);
        warn(&mut stage, "desk", &disk("/"));
        is_whole(&stage, DISK);
        hides(
            &stage,
            &["Show details", "1 warning", "A background task failed"],
        );
        let button = format!("Show the machine: {DISK}");
        is_a_word(&stage, &button);
        stage.click(&button);
        shows(&stage, &["More for desk"]);
    }
}

#[test]
fn a_warning_leads_to_the_log() {
    let mut stage = stage(WIDE);
    warn(&mut stage, "desk", &disk("/"));
    stage.click("See the log");
    stage.wait_for("It is here. The computer is on for 4 days.");
}

#[test]
fn several_warnings_are_one_line_until_it_is_opened() {
    let mut stage = stage(WIDE);
    warn(&mut stage, "desk", &disk("/"));
    warn(&mut stage, "laptop", &memory());
    warn(&mut stage, "desk", &hot(1_010));
    // The same part again: one line, with what was said last.
    warn(&mut stage, "desk", &hot(1_040));
    shows(&stage, &["3 warnings"]);
    hides(&stage, &[DISK, MEMORY]);
    is_a_word(&stage, "Show them: 3 warnings");
    stage.click("Show them: 3 warnings");
    shows(&stage, &[DISK, MEMORY, "104 °C"]);
    hides(&stage, &["101 °C"]);
    stage.click(&format!("Dismiss: {DISK}"));
    shows(&stage, &["2 warnings", MEMORY]);
}

#[test]
fn a_fault_is_never_hidden_among_warnings() {
    let mut stage = stage(NARROW);
    warn(&mut stage, "desk", &disk("/"));
    warn(&mut stage, "laptop", &memory());
    fail(&mut stage, "the folder is gone");
    warn(&mut stage, "desk", &hot(1_010));
    is_whole(&stage, FAILED);
    is_whole(&stage, "3 warnings");
    let top = |words: &str| stage.window.get_by_label(words).rect().top();
    assert!(top(FAILED) < top("3 warnings"));
}

#[test]
fn warnings_do_not_hide_what_waits() {
    let mut stage = Stage::new(Some(data::busy()), WIDE);
    stage.view("Agents");
    warn(&mut stage, "desk", &disk("/"));
    shows(&stage, &["Allow ", DISK]);
}

#[test]
fn a_warning_goes_when_its_machine_is_better() {
    let mut stage = stage(WIDE);
    warn(&mut stage, "desk", &disk("/"));
    warn(&mut stage, "laptop", &memory());
    shows(&stage, &["2 warnings"]);
    stage.daemon.as_ref().unwrap().change(|state| {
        let facts = state.status.machines[0].facts.as_mut().unwrap();
        facts.warnings.clear();
    });
    stage.wait_for(MEMORY);
    hides(&stage, &["warnings", DISK]);
}
