//! The log of murmur: what it did on all own machines, how they were, and who reaches whom.

mod events;
mod machines;
mod reach;
mod records;

use eframe::egui::{Align, Ui};
use murmur_proto::{Failure, LogLook};

use crate::{
    app::App,
    control, icons,
    kit::{self, Button},
    logs::{Tab, words},
    overlays::{Overlay, failure_lines, login, pin::PinPrompt},
    shell, text,
    theme::{self, Tone},
};

const WIDEST: f32 = 1100.0;
const ABOUT: &str = "What murmur did on all your machines. Texts of messages are never in it.";

pub fn show(app: &mut App, ui: &mut Ui) {
    super::header(app, ui, "Log", ABOUT, |app, ui| shell::lock(app, ui, true));
    let tabs = [
        (Tab::Events, "Events"),
        (Tab::Machines, "Machines"),
        (Tab::Reach, "Connections"),
    ];
    if let Some(tab) = kit::segmented(ui, &tabs, Some(app.logs.tab)) {
        app.logs.tab = tab;
    }
    match app.logs.tab {
        Tab::Events => events::show(app, ui),
        Tab::Machines => {
            let ranges = [(false, "Last hour"), (true, "Last day")];
            if let Some(day) = kit::segmented(ui, &ranges, Some(app.logs.day)) {
                app.logs.choose_day(day);
            }
            looked(app, ui, "log machines", machines::show);
        }
        Tab::Reach => looked(app, ui, "log ways", reach::show),
    }
}

/// Both parts show the same answer, and so the same words where there is none.
fn looked(
    app: &mut App,
    ui: &mut Ui,
    id: &str,
    contents: impl FnOnce(&mut App, &mut Ui, &LogLook),
) {
    let is_locked = app.model.is_locked();
    let failure = app.logs.look_failure.clone();
    if is_locked
        || failure
            .as_ref()
            .is_some_and(|one| one.code == control::LOCKED)
    {
        kit::badge(ui, icons::LOCK, "Locked", Tone::Plain);
        kit::note(ui, "This needs the PIN of the room.");
        let unlock = Button::new("Unlock").icon(icons::LOCK_OPEN).primary();
        if ui.add(unlock.blocked(app.model.blocked())).clicked() {
            app.overlay = Some(Overlay::Pin(PinPrompt::unlock()));
            app.logs.look_again();
        }
        return;
    }
    let Some(look) = app.logs.look.clone() else {
        match failure {
            Some(failure) => failed_look(app, ui, &failure),
            None => kit::loading(ui, "Asking the machines"),
        }
        return;
    };
    kit::column(ui, id, WIDEST, |ui| {
        if let Some(failure) = failure {
            let time = words::time(look.until, text::now());
            let words = format!("This is from {time}. The newest answer did not come.");
            kit::text(ui, words, theme::medium(theme::BODY), Some(Tone::Warn));
            failure_lines(ui, &failure);
        }
        contents(app, ui, &look);
    });
}

fn failed_look(app: &mut App, ui: &mut Ui, failure: &Failure) {
    failure_lines(ui, failure);
    let needs_login = failure.code == control::NEEDS_LOGIN[0];
    let word = if needs_login { "Log in" } else { "Try again" };
    if ui
        .add(Button::new(word).primary().blocked(app.model.blocked()))
        .clicked()
    {
        if needs_login {
            login::hold(&mut app.overlay, None, &failure.code);
        }
        app.logs.look_again();
    }
}

/// A line with an icon at its left, which may take several lines.
fn with_icon(ui: &mut Ui, (glyph, tone): (&str, Tone), contents: impl FnOnce(&mut Ui)) {
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        kit::icon(ui, glyph, theme::ICON, tone);
        ui.with_layout(eframe::egui::Layout::top_down(Align::Min), |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            contents(ui);
        });
    });
}
