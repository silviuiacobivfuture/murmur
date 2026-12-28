//! Choosing where the window opens.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use support::{data, stage::Stage};

/// Tall enough to show all settings at once.
const SIZE: (f32, f32) = (1120.0, 5000.0);

#[test]
fn the_choice_is_kept_for_the_next_window() {
    let mut stage = Stage::new(Some(data::busy()), SIZE);
    stage.click("Settings");
    assert!(stage.shows("At the right edge"));
    stage.click("In the middle");
    let kept = || std::fs::read_to_string(stage.folder.path().join("window.json")).unwrap();
    assert!(kept().contains(r#""at": "middle""#), "{}", kept());
}
