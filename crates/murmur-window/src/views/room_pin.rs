//! The PIN of the room that is shown: whether there is one, whether it is unlocked
//! now, and what can be done about it.

use eframe::egui::Ui;

use super::room_state::{line, wrong};
use crate::{
    action::PinChange,
    app::App,
    icons,
    kit::{self, Button, Entry},
    overlays::{Overlay, pin::PinPrompt},
    theme::Tone,
};

pub fn show(app: &mut App, ui: &mut Ui, is_set: bool) {
    let mut change = None;
    let (glyph, word, tone) = match (is_set, app.model.is_locked()) {
        (false, _) => (icons::LOCK_OPEN, "No PIN", Tone::Warn),
        (true, true) => (icons::LOCK, "Set, locked", Tone::Good),
        (true, false) => (icons::LOCK_OPEN, "Set, unlocked now", Tone::Accent),
    };
    let state = |ui: &mut Ui| {
        kit::badge(ui, glyph, word, tone);
    };
    line(ui, "PIN", state, |ui| match is_set {
        true => change = changes(app, ui),
        false => {
            let set = Button::new("Set a PIN").icon(icons::LOCK).primary();
            if ui.add(set.blocked(app.model.blocked())).clicked() {
                change = Some(PinChange::Set);
            }
        }
    });
    if !is_set {
        wrong(
            ui,
            "Without a PIN, an agent that runs commands could allow its own messages or write as \
             you.",
        );
    }
    if let Some(change) = change {
        app.overlay = Some(Overlay::Pin(PinPrompt::edit(change)));
    }
}

/// What can be done with a PIN that is set, behind one button.
fn changes(app: &App, ui: &mut Ui) -> Option<PinChange> {
    let blocked = app.model.blocked();
    // In a room of somebody else there is no password that shows who asks.
    let guest = app.model.guest();
    let guest = guest.map(|_| "Only the owner of a room knows its password");
    let entry = |name, about, blocked| Entry {
        glyph: icons::LOCK,
        name,
        about,
        blocked,
    };
    let entries = [
        entry("Change the PIN", "You type the PIN of now first.", blocked),
        entry("Remove the PIN", "You type it once more.", blocked),
        entry(
            "Forgot the PIN",
            "The password of the room sets a new one.",
            blocked.or(guest),
        ),
    ];
    let open = Button::new("Change")
        .opens()
        .named("Change or remove the PIN");
    let open = ui.add(open.blocked(blocked));
    let chosen = kit::actions(&open, &entries)?;
    [PinChange::Change, PinChange::Remove, PinChange::Forgot]
        .into_iter()
        .nth(chosen)
}
