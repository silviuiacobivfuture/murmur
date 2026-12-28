//! The pictures of the README, so that it never shows other words than the
//! window. They go to `docs/images`, 1680 and 585 pixels wide.

use eframe::egui::Key;

use super::{
    Shots, open,
    support::{cards, data},
    widths,
};

const SIZE: (f32, f32) = (1280.0, 800.0);

pub fn all(shots: &Shots) {
    let mut stage = open(Some(widths::state()), SIZE);
    stage.view("Agents");
    shots.save(&mut stage, "overview");

    for (size, name) in [(SIZE, "approvals"), ((390.0, 800.0), "phone")] {
        let mut state = data::busy();
        state.status.approvals.clear();
        state.status.dialogs = vec![cards::permission(1, cards::COMMAND, false)];
        let mut stage = open(Some(state), size);
        stage.ctrl(Key::Num1);
        shots.save(&mut stage, name);
    }
}
