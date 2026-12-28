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
    let path = stage.folder.path().join("window.json");
    let kept = || std::fs::read_to_string(&path).unwrap_or_default();
    // Which one is chosen at first depends on the system, and choosing that
    // again changes nothing.
    for (label, at) in [("At the right edge", "edge"), ("In the middle", "middle")] {
        stage.click(label);
        let is_first = kept().is_empty() && at == "edge";
        let kept_at = kept().contains(&format!(r#""at": "{at}""#));
        assert!(is_first || kept_at, "{at}: {}", kept());
    }
}
