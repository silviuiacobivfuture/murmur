//! The PIN that new rooms of this machine can begin with, as part of the settings. Nobody
//! can read it, only use it.

use eframe::egui::{Align, Layout, Ui};

use crate::{
    action::PinChange,
    app::App,
    icons,
    kit::{self, Button},
    manage::Kept,
    overlays::{self, Overlay, defaults::DefaultEdit},
    theme::{self, Tone},
};

pub fn show(app: &mut App, ui: &mut Ui) {
    let now = match app.loaded.defaults() {
        Some(Ok(now)) => *now,
        Some(Err(failure)) => return overlays::failure_lines(ui, failure),
        None => {
            kit::faint(ui, "Asking");
            return;
        }
    };
    one(app, ui, Kept::Pin, now.pin);
    // Until 0.6. It counts for nothing now, and can only go.
    if now.password {
        one(app, ui, Kept::Password, true);
    }
}

fn one(app: &mut App, ui: &mut Ui, kept: Kept, is_set: bool) {
    let blocked = app.model.blocked();
    let what = kept.word();
    let mut wanted = None;
    kit::controls(ui, |ui| {
        kit::right(ui, |ui| {
            let changes: &[_] = match (is_set, kept) {
                (true, Kept::Password) => &[PinChange::Remove],
                (true, Kept::Pin) => &[PinChange::Remove, PinChange::Change],
                (false, _) => &[PinChange::Set],
            };
            for change in changes {
                let word = word(*change);
                let name = format!("{word} the default {what}");
                let button = Button::new(word).named(&name).blocked(blocked);
                if ui.add(button).clicked() {
                    wanted = Some(*change);
                }
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let title = match kept {
                    Kept::Password => "Password",
                    Kept::Pin => "PIN",
                };
                kit::text(ui, title, theme::medium(theme::BODY), None);
                match is_set {
                    true => kit::badge(ui, icons::LOCK, "Set", Tone::Good),
                    false => kit::badge(ui, icons::LOCK_OPEN, "Not set", Tone::Plain),
                };
            });
        });
    });
    kit::note(ui, kept.about());
    if let Some(change) = wanted {
        app.overlay = Some(Overlay::Default(DefaultEdit::new(kept, change)));
    }
}

pub fn word(change: PinChange) -> &'static str {
    match change {
        PinChange::Set => "Set",
        PinChange::Change | PinChange::Forgot => "Change",
        PinChange::Remove => "Remove",
    }
}
