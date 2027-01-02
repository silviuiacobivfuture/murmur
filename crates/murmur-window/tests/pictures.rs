//! Pictures in place of file names, and how much is kept.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use eframe::egui::{Key, Modifiers};
use murmur_proto::{Attachment, ClipAsk, Event, FileLimits, Request};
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
    stage.ctrl(Key::Num7);
    stage.wait_for("Picture login.png");
    assert!(!stage.shows("Picture notes.txt"));
    stage.settle();
    assert_eq!(asked(&stage), 1);
}

#[test]
fn the_limits_for_files_can_be_changed() {
    let mut stage = Stage::new(Some(data::busy()), (1120.0, 5000.0));
    stage.room("home");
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

#[test]
fn the_parts_of_the_last_copy_are_shown_and_go_one_by_one_or_all() {
    let mut state = data::empty();
    let text = Attachment {
        media_type: Attachment::TEXT.into(),
        ..data::file("cargo test.txt", 10)
    };
    let hash = text.hash;
    let old = vec![data::file("old.txt", 10)];
    for (number, files) in [(980, old), (990, vec![text, data::file("plan.pdf", 9)])] {
        let clip = data::item(
            data::LAPTOP,
            "laptop",
            number,
            2000 - number,
            Event::ClipFiles(files),
        );
        state.history.insert(0, clip);
    }
    let mut stage = Stage::new(Some(state), SIZE);
    stage.ctrl(Key::Num7);
    stage.wait_for("The next paste gives 1 text and 1 file");
    stage.click("Remove cargo test");
    stage.wait_for("Removed cargo test");
    stage.click("Clear");
    stage.wait_for("The shared clipboard is empty");
    let asked = stage.seen();
    for ask in [ClipAsk::Remove { hash }, ClipAsk::Clear] {
        assert!(asked.contains(&Request::Clip(ask)));
    }
}
