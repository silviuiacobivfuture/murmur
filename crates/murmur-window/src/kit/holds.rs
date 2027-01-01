//! Parts that keep their place: lines that may become several, and heights that are
//! free before there is something in them.

use eframe::egui::Ui;

use super::controls;
use crate::theme;

/// Buttons that go on in the next line where one is too narrow.
pub fn several<R>(ui: &mut Ui, contents: impl FnOnce(&mut Ui) -> R) -> R {
    match theme::is_small(ui) {
        true => {
            let drawn = ui.scope(|ui| {
                // What is lower than a button is in the middle beside it.
                ui.spacing_mut().interact_size.y = theme::control(ui);
                ui.horizontal_wrapped(contents).inner
            });
            drawn.inner
        }
        false => controls(ui, contents),
    }
}

/// Keeps this height free, also while the contents are still awaited, so that
/// nothing below them moves when they arrive.
pub fn held(ui: &mut Ui, height: f32, contents: impl FnOnce(&mut Ui)) {
    ui.vertical(|ui| {
        ui.set_width(ui.available_width());
        ui.set_min_height(height);
        contents(ui);
    });
}
