//! Pictures in place of file names, and how much is kept.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use eframe::egui::{Key, Modifiers};
use murmur_proto::{Event, FileLimits, Request};
use support::{data, stage::Stage};

const SIZE: (f32, f32) = (1120.0, 740.0);

fn asked(stage: &Stage) -> usize {
    let all = stage.seen();
    let previews = all.iter().filter(|r| matches!(r, Request::Preview { .. }));
    previews.count()
}

#[test]
fn a_copied_picture_is_shown_and_asked_for_once() {
    let mut state = data::empty();
    let files = vec![data::file("login.png", 90_000), data::file("notes.txt", 10)];
    let clip = data::item(data::LAPTOP, "laptop", 990, 1000, Event::ClipFiles(files));
    state.history.insert(0, clip);
    let mut stage = Stage::new(Some(state), SIZE);
    assert_eq!(asked(&stage), 0, "nothing on this view shows it");
    stage.ctrl(Key::Num3);
    stage.wait_for("Picture login.png");
    assert!(!stage.shows("Picture notes.txt"));
    stage.settle();
    assert_eq!(asked(&stage), 1);
}

#[test]
fn the_limits_for_files_can_be_changed() {
    let mut stage = Stage::new(Some(data::busy()), (1120.0, 3000.0));
    stage.ctrl(Key::Num7);
    stage.wait_for("2.3 GB of 10 GB from other machines");
    assert!(stage.shows("Come by themselves up to 1.0 GB each"));
    stage.click("Change the limits for Files");
    assert!(stage.shows("Change the limits for files"));
    stage.press(Modifiers::COMMAND, Key::A);
    stage.write("25");
    stage.key(Key::Enter);
    stage.wait_for("Storage limits changed");
    let limits = FileLimits {
        space: 25_000_000_000,
        automatic: 1_000_000_000,
    };
    let changes = stage.seen();
    let change = changes
        .iter()
        .find(|r| matches!(r, Request::SetFileLimits { .. }));
    assert_eq!(change, Some(&Request::SetFileLimits { limits }));
}
