//! Pictures and texts among the files.

use eframe::egui::Key;

use super::{LARGE, Shots, open, support::data};

pub fn all(shots: &Shots) {
    let mut state = data::busy();
    let files = vec![
        data::file("login-page.png", 184_000),
        data::file("notes.txt", 2_100),
    ];
    let clip = murmur_proto::Event::ClipFiles(files);
    let clip = data::item(data::LAPTOP, "laptop", 990, 60_000, clip);
    state.history.insert(0, clip);
    let mut stage = open(Some(state), LARGE);
    stage.ctrl(Key::Num7);
    shots.save(&mut stage, "pictures-clipboard");
    let mut stage = open(Some(data::busy()), (1120.0, 2600.0));
    stage.ctrl(Key::Num9);
    shots.save(&mut stage, "pictures-settings");
    stage.click("Change the limits for Files");
    shots.save(&mut stage, "pictures-limits");
}
