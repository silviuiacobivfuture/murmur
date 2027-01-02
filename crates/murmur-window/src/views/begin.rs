//! On which machines agents may start, by the Human or by murmur.

use eframe::egui::Ui;
use murmur_core::Label;
use murmur_proto::{Area, MachineInfo, Request, StartLack, Status};

use super::{
    joining,
    serving::{facts, own},
};
use crate::{
    action::Action,
    app::App,
    icons,
    kit::{self, Button, segmented},
    overlays::permit,
    theme,
};

const MEANS: &str = "If the lead is gone for 3 minutes, murmur then starts a new one \
                     there by itself, at most 6 in a day. This needs a PIN for the room. A new \
                     room also gets its first lead this way. You can start agents there from any \
                     screen, also from your phone. It uses your Claude plan.";

fn may_start(machine: &MachineInfo) -> bool {
    facts(machine).is_some_and(|facts| facts.start_allowed)
}

fn allow(app: &mut App, machine: &Label, allowed: bool) {
    let action = Action::AllowStart(machine.clone(), allowed);
    app.act(action, Request::AllowStart { allowed });
}

/// Whether this machine may start one, and what the others said.
pub fn settings(app: &mut App, ui: &mut Ui, status: &Status) {
    let Some(this) = status.machines.iter().find(|machine| machine.is_this) else {
        return;
    };
    let title = format!("May start Claude on {}", this.name);
    let mut choice = |ui: &mut Ui| {
        let Some(facts) = facts(this) else {
            kit::faint(ui, "Not known yet");
            return;
        };
        let options = [(false, "No"), (true, "Yes")];
        if let Some(allowed) = segmented(ui, &options, Some(facts.start_allowed))
            && app.model.is_online()
        {
            allow(app, &this.name, allowed);
        }
    };
    if theme::is_small(ui) {
        kit::text(ui, title, theme::medium(theme::BODY), None);
        kit::controls(ui, choice);
    } else {
        kit::controls(ui, |ui| {
            kit::text(ui, title, theme::medium(theme::BODY), None);
            choice(ui);
        });
    }
    kit::note(ui, MEANS);
    for machine in own(status).filter(|machine| !machine.is_this) {
        other(app, ui, machine);
    }
}

/// Each one has its own button, so nobody has to look for the place.
fn other(app: &mut App, ui: &mut Ui, machine: &MachineInfo) {
    let name = &machine.name;
    ui.push_id(("starts on", machine.id), |ui| {
        if let Some(lack) = StartLack::of(machine) {
            joining::lack_line(app, ui, machine, lack);
            return;
        }
        let (line, word, glyph) = match may_start(machine) {
            true => ("allows it.", "Open", icons::CARET_RIGHT),
            false => ("does not allow it yet.", "Allow it on", icons::CHECK),
        };
        kit::note(ui, format!("{name} {line}"));
        let word = format!("{word} {name}");
        let button = Button::new(&word).icon(glyph).small();
        if ui.add(button.blocked(app.model.blocked())).clicked() {
            match may_start(machine) {
                true => app.open_machine(name),
                false => permit::open(app, name, Area::Starts),
            }
        }
    });
}
