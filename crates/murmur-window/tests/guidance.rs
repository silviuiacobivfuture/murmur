//! What the window shows without being asked.
// The window needs i3, and its stand-in for the daemon a Unix socket.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use eframe::egui::Key;
use support::{data, stage::Stage};

const SIZE: (f32, f32) = (1120.0, 740.0);

#[test]
fn a_question_is_shown_on_every_view_once_no_message_waits() {
    let mut state = data::busy();
    state.status.approvals.clear();
    let author = state.status.machines[1].id;
    let question = murmur_proto::Event::Question(murmur_proto::Question {
        from: "design-tokens".parse().unwrap(),
        text: "Which blue is the brand colour?".into(),
        why: String::new(),
        options: Vec::new(),
    });
    let question = data::item(author, "laptop", 950, 60_000, question);
    state.status.questions.push(question);
    let mut stage = Stage::new(Some(state), SIZE);
    assert!(stage.shows("design-tokens@laptop asks you"));
    stage.click("Answer");
    assert!(stage.shows("Approvals"));
    assert!(!stage.shows("design-tokens@laptop asks you"));
}

#[test]
fn settings_say_whether_a_phone_reached_the_page() {
    let mut stage = Stage::new(Some(data::busy()), SIZE);
    stage.ctrl(Key::Num7);
    assert!(stage.shows("No other device has opened it yet"));
    let mut state = data::busy();
    state.status.visits.push(murmur_proto::Visit {
        address: "100.64.0.9".parse().unwrap(),
        at: 0,
    });
    let mut stage = Stage::new(Some(state), SIZE);
    stage.ctrl(Key::Num7);
    assert!(stage.shows("Last opened from 100.64.0.9"));
}
