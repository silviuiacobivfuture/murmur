//! What stands in place of the words of a borrowed room until the Human logs in.

use eframe::egui::{Label, Ui};

use crate::{
    app::App,
    icons,
    kit::{self, Button},
    overlays::login,
    share::Borrowed,
    text, theme,
};

/// Whether the daemon keeps the words back. A room without any word is else just quiet.
pub fn is_over(app: &App, one: &Borrowed) -> bool {
    let status = app.model.status.as_ref();
    let login = status.and_then(|status| status.login.as_ref());
    login.is_some_and(|login| !login.logged_in) && one.is_veiled()
}

pub fn show(app: &mut App, ui: &mut Ui, one: &Borrowed) {
    let status = app.model.status.as_ref();
    let login = status.and_then(|status| status.login.as_ref());
    let has_password = login.is_some_and(|login| login.has_password);
    let waits = one.entries().len();
    let what = match waits {
        0 => format!("The messages in the room of {}", one.owner()),
        _ => {
            let things = text::plural(waits as u64, "thing waits", "things wait");
            format!("{things} in the room of {}", one.owner())
        }
    };
    let blocked = app.model.blocked().map(ToOwned::to_owned);
    ui.push_id(("veil", &one.key), |ui| {
        kit::block(ui, |ui| {
            ui.horizontal_top(|ui| {
                kit::icon(ui, icons::LOCK, theme::ICON_LIST, theme::Tone::Plain);
                ui.vertical(|ui| {
                    kit::heading(ui, "Log in to see it");
                    ui.add(Label::new(what).wrap());
                });
            });
            let words = match has_password {
                true => "On this computer, murmur shows it only after you type your password.",
                false => "You have no murmur password yet. Choose one first.",
            };
            kit::note(ui, words);
            let label = if has_password {
                "Log in"
            } else {
                "Open the settings"
            };
            let button = Button::new(label).primary().blocked(blocked.as_deref());
            if ui.add(button).clicked() {
                match has_password {
                    true => login::hold(&mut app.overlay, None, ""),
                    false => app.open_password(ui.ctx()),
                }
            }
        });
    });
}
