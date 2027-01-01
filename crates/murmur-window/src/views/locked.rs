//! What a view shows while the room is locked, and that it goes on after the PIN.

use eframe::egui::Ui;
use murmur_proto::{Failure, Reply};

use crate::{
    app::App,
    control, icons,
    kit::{self, Button},
    overlays::{Overlay, pin::PinPrompt},
};

fn is_lock(failure: &Failure) -> bool {
    failure.code == control::LOCKED
}

impl App {
    /// An answer that needs the PIN tells that it was not given yet.
    pub(crate) fn note_lock(&mut self, result: &Result<Reply, Failure>) {
        if result.as_ref().is_err_and(is_lock) {
            self.model.unlocked = false;
        }
    }

    /// Whether the PIN was given since this was refused without it.
    pub(crate) fn is_open_again(&self, failure: Option<&Failure>) -> bool {
        self.model.unlocked && failure.is_some_and(is_lock)
    }
}

/// Returns whether it is locked, and then nothing else is shown.
pub fn show(app: &mut App, ui: &mut Ui) -> bool {
    if !app.model.is_locked() {
        return false;
    }
    let words = "This needs the PIN of the room.";
    kit::empty(ui, icons::LOCK, "Locked", words);
    let unlock = Button::new("Unlock").icon(icons::LOCK_OPEN).primary();
    let unlock = unlock.blocked(app.model.blocked());
    if ui.vertical_centered(|ui| ui.add(unlock)).inner.clicked() {
        app.overlay = Some(Overlay::Pin(PinPrompt::unlock()));
    }
    true
}
