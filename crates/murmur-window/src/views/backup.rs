//! Backups in the settings of this machine, and the way to say that a machine is lost.

use eframe::egui::Ui;
use murmur_core::Label;
use murmur_proto::{BackupState, Sections};

use super::{
    fields::setting,
    room_state::{line, wrong},
};
use crate::{
    app::App,
    icons,
    kit::{self, Button},
    overlays::{
        Overlay,
        backup::{BackupSheet, What},
        failure_lines,
    },
    text,
    theme::{self, Tone},
};

/// Titles, each with its lines.
pub fn told(ui: &mut Ui, all: Sections) {
    for (title, lines) in all {
        kit::text(ui, title, theme::medium(theme::BODY), None);
        for line in lines {
            kit::note(ui, line);
        }
    }
}

pub fn show(app: &mut App, ui: &mut Ui) {
    app.look_at_backups();
    let blocked = app.model.blocked().map(ToOwned::to_owned);
    let blocked = blocked.as_deref();
    let about = "Your rooms, messages, settings and texts. It has a password of its own.";
    let make = setting(ui, "Backup", about, |ui| {
        let make = Button::new("Make a backup").primary().blocked(blocked);
        ui.add(make).clicked()
    });
    let Some(state) = app.backup.state.clone() else {
        match app.backup.failure.clone() {
            Some(failure) => {
                failure_lines(ui, &failure);
                if ui.add(Button::new("Try again").blocked(blocked)).clicked() {
                    app.backup.is_stale();
                }
            }
            None => {
                kit::faint(ui, "Looking for the backups");
            }
        }
        if make {
            app.open_backup(What::Make);
        }
        return;
    };
    let change = automatic(ui, &state, blocked);
    let about = "On this computer or a new one. First you see what is in the backup.";
    let restore = setting(ui, "Restore", about, |ui| {
        let restore = Button::new("Choose").named("Choose a backup to bring back");
        ui.add(restore.blocked(blocked)).clicked()
    });
    let chosen = files(ui, &state, blocked);
    if make {
        app.open_backup(What::Make);
    } else if change {
        app.open_backup(What::Auto);
    } else if restore {
        app.open_backup(What::Restore);
    } else if let Some(index) = chosen
        && let Some(file) = state.files.get(index)
    {
        let sheet = BackupSheet::of(&file.file, app);
        app.overlay = Some(Overlay::Backup(Box::new(sheet)));
    }
}

fn automatic(ui: &mut Ui, state: &BackupState, blocked: Option<&str>) -> bool {
    let (glyph, word, tone) = match (state.auto.on, &state.problem) {
        (true, Some(_)) => (icons::WARNING, "Does not work", Tone::Warn),
        (true, None) => (icons::CHECK, "On", Tone::Good),
        (false, _) => (icons::CLOCK, "Off", Tone::Plain),
    };
    let mut pressed = false;
    line(
        ui,
        "Automatic backups",
        |ui| {
            kit::badge(ui, glyph, word, tone);
        },
        |ui| {
            let (word, name) = match state.auto.on {
                true => ("Change", "Change the automatic backups"),
                false => ("Turn on", "Turn on automatic backups"),
            };
            let button = Button::new(word).named(name).blocked(blocked);
            pressed = ui.add(button).clicked();
        },
    );
    if let Some(problem) = state.problem.as_ref().filter(|_| state.auto.on) {
        failure_lines(ui, problem);
    }
    for line in state.words(text::FORMS) {
        wrong(ui, &line);
    }
    pressed
}

/// Returns which of them the Human wants to bring back.
fn files(ui: &mut Ui, state: &BackupState, blocked: Option<&str>) -> Option<usize> {
    if state.files.is_empty() {
        kit::note(ui, "No backup is on this machine yet.");
        return None;
    }
    let title = "Backups on this machine";
    kit::text(ui, title, theme::medium(theme::BODY), None);
    let mut chosen = None;
    for (index, file) in state.files.iter().enumerate() {
        let at = text::exact(file.at);
        let of = file.of.as_ref();
        let of = of.map_or_else(String::new, |of| format!(", of {of}"));
        let about = format!("{}{of}. {}", text::size(file.bytes), file.file.display());
        let pressed = setting(ui, &at, &about, |ui| {
            let name = format!("Restore the backup of {at}{of}");
            let button = Button::new("Restore").named(&name).small();
            ui.add(button.blocked(blocked)).clicked()
        });
        if pressed {
            chosen = Some(index);
        }
    }
    chosen
}

/// On the page of a machine of the Human, which is not this one.
pub fn lost(app: &mut App, ui: &mut Ui, machine: &Label) {
    let blocked = app.model.blocked().map(ToOwned::to_owned);
    let about = "It was stolen or does not come back. It leaves all your rooms in one step.";
    let pressed = setting(ui, "This machine is lost", about, |ui| {
        let name = format!("This machine is lost: {machine}");
        let button = Button::new("It is lost").named(&name).danger();
        ui.add(button.blocked(blocked.as_deref())).clicked()
    });
    if pressed {
        app.open_backup(What::Lost(machine.clone()));
    }
}
