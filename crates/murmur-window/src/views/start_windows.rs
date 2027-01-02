//! Whether new agents get a terminal window: for all machines in the settings, and for one
//! machine on its page.

use eframe::egui::Ui;
use murmur_proto::{DefaultsAsk, MachineSettings, Request, START_WINDOWS, StartWindows};

use super::machine::choice;
use crate::{action::Action, app::App, kit};

fn change(shown: Option<bool>, everywhere: bool) -> Request {
    Request::Defaults(DefaultsAsk::Windows { shown, everywhere })
}

pub fn show(app: &mut App, ui: &mut Ui, now: &StartWindows) {
    let mut all = now.all;
    ui.add_enabled_ui(app.model.blocked().is_none(), |ui| {
        kit::check(ui, &mut all, START_WINDOWS);
    });
    if all != now.all {
        app.act(Action::StartWindows(all), change(Some(all), true));
    }
    let own = app.this_machine_name();
    if now.own.is_some() {
        let words = format!("{own} has a choice of its own. You change it on its page.");
        kit::note(ui, &words);
    }
    kit::note(ui, &now.about(&own));
}

/// For the page of one machine. Returns what was chosen.
pub fn of_machine(ui: &mut Ui, machine: &str, now: &MachineSettings) -> Option<Request> {
    let now = &now.start_windows;
    let as_all = match now.all {
        true => "As all: on",
        false => "As all: off",
    };
    let ways = [(None, as_all), (Some(true), "On"), (Some(false), "Off")];
    let chosen = choice(ui, START_WINDOWS, &now.about(machine), &ways, now.own)?;
    Some(change(chosen, false))
}
