//! Agents that are closed, and those of whom only messages are left.
// The window needs i3, and its stand-in for the daemon a Unix socket.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use eframe::egui::Key;
use murmur_proto::{Delivery, Item, Request};
use support::{
    data::{self, Letter, letter},
    look::{hides, shows},
    stage::Stage,
};

/// High enough for the whole list.
const SIZE: (f32, f32) = (1120.0, 1100.0);
const REMOVED: &str = "Removed agents (2)";

fn to(n: u64, whom: &str, text: &str, state: Delivery) -> Item {
    let letter = |ago| {
        letter(
            n,
            ago,
            &Letter {
                from: None,
                on: "desk",
                to: whom,
                group: None,
                text,
                state,
            },
        )
    };
    letter(n * 60_000)
}

fn messages(history: Vec<Item>) -> Stage {
    let mut state = data::busy();
    state.history = history;
    let mut stage = Stage::new(Some(state), SIZE);
    stage.view("Chats");
    stage
}

#[test]
fn removed_agents_are_behind_one_line_and_cannot_be_written_to() {
    let mut stage = messages(vec![
        to(1, "old@desk", "the newest", Delivery::Delivered),
        to(2, "reviewer@desk", "still here", Delivery::Delivered),
        to(3, "build@gone", "its machine left", Delivery::Delivered),
    ]);
    // The newest of those that are there is open, not the newest of all.
    shows(&stage, &[REMOVED, "Write to Code reviewer"]);
    hides(&stage, &["the newest", "its machine left"]);
    stage.click(REMOVED);
    stage.settle();
    // Small lines, without what was said last.
    shows(&stage, &["old, old@desk", "build, build@build-box"]);
    hides(&stage, &["the newest", "its machine left"]);
    stage.click("old, old@desk");
    stage.settle();
    shows(&stage, &["the newest", "old was removed from this room"]);
    stage.write("hello?");
    stage.key(Key::Enter);
    let is_sent = |request: &Request| matches!(request, Request::Send { .. });
    assert!(!stage.seen().iter().any(is_sent));
}

#[test]
fn a_message_to_a_closed_claude_waits_until_it_is_opened() {
    let mut stage = messages(vec![to(1, "docs@desk", "Is it done?", Delivery::Ready)]);
    shows(&stage, &["Waits until Claude is opened"]);
    hides(&stage, &["Waking agent"]);
    stage.daemon.as_ref().unwrap().change(|state| {
        state.status.machines[0].agents[2].status = murmur_proto::AgentStatus::Idle;
    });
    stage.wait_for("Waking agent");
    hides(&stage, &["Waits until"]);
}
