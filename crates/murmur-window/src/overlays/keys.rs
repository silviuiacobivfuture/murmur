//! What the fields and lists of dialogs share.

use eframe::egui::{self, Key, Response, Ui};

/// Gives the focus to the first field of a dialog once.
pub(super) fn focus_once(done: &mut bool, response: &Response) {
    if !std::mem::replace(done, true) {
        response.request_focus();
    }
}

/// Moves a selection with the arrow keys, which the text field does not use.
pub(super) fn arrows(ui: &Ui, selected: &mut usize, count: usize) -> bool {
    let pressed = |key| ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, key));
    let last = count.saturating_sub(1);
    let before = *selected;
    if pressed(Key::ArrowDown) {
        *selected += 1;
    }
    if pressed(Key::ArrowUp) {
        *selected = selected.saturating_sub(1);
    }
    *selected = (*selected).min(last);
    *selected != before
}
