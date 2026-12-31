//! The PIN of the room that is shown: whether there is one, whether it is unlocked
//! now, and what can be done about it.

use eframe::egui::Ui;

use super::room_state::line;
use crate::{
    action::PinChange,
    app::App,
    icons,
    kit::{self, Button},
    overlays::{Overlay, pin::PinPrompt},
    theme::{self, Tone},
};

pub fn show(app: &mut App, ui: &mut Ui, is_set: bool) {
    let mut change = None;
    let small = theme::is_small(ui);
    let (glyph, word, tone) = match (is_set, app.model.is_locked()) {
        (false, _) => (icons::LOCK_OPEN, "No PIN", Tone::Warn),
        (true, true) => (icons::LOCK, "Set, locked", Tone::Good),
        (true, false) => (icons::LOCK_OPEN, "Set, unlocked now", Tone::Accent),
    };
    let state = |ui: &mut Ui| {
        kit::badge(ui, glyph, word, tone);
    };
    line(ui, "PIN", state, |ui| {
        if !is_set || !small {
            buttons(app, ui, is_set, &mut change);
        }
    });
    if is_set && small {
        ui.horizontal_wrapped(|ui| buttons(app, ui, is_set, &mut change));
    }
    kit::note(
        ui,
        match is_set {
            false => {
                "Without a PIN, an agent that runs commands could allow its own messages or write \
                 as you."
            }
            true => {
                "murmur asks for it once before you write messages, allow messages or change \
                 settings. The window locks again after 10 minutes without input, or with the key L. \
                 Notifications cannot allow a message."
            }
        },
    );
    if let Some(change) = change {
        app.overlay = Some(Overlay::Pin(PinPrompt::edit(change)));
    }
}

fn buttons(app: &App, ui: &mut Ui, is_set: bool, change: &mut Option<PinChange>) {
    let blocked = app.model.blocked();
    if !is_set {
        let set = Button::new("Set a PIN").icon(icons::LOCK).primary();
        if ui.add(set.blocked(blocked)).clicked() {
            *change = Some(PinChange::Set);
        }
        return;
    }
    // In a room of somebody else there is no password that shows who asks.
    let guest = app.model.guest();
    let guest = guest.map(|_| "Only the owner of a room knows its password");
    let mut all = [
        ("Change", PinChange::Change, None),
        ("Remove", PinChange::Remove, None),
        ("Forgot it", PinChange::Forgot, guest),
    ];
    // The other way round from the right end.
    if ui.layout().prefer_right_to_left() {
        all.reverse();
    }
    for (word, what, why_not) in all {
        let name = match what {
            PinChange::Forgot => "Forgot the PIN".to_owned(),
            _ => format!("{word} the PIN"),
        };
        let button = Button::new(word).named(&name);
        if ui.add(button.blocked(blocked.or(why_not))).clicked() {
            *change = Some(what);
        }
    }
}
