//! Who is in a room: people, their machines and phones, and the main machine.

use eframe::egui::{Align, Layout, Ui};
use murmur_proto::{MachineInfo, Status};

use super::{all_rooms, humans, overview, roles};
use crate::{
    app::{App, View},
    icons,
    kit::{self, Button, machine_icon},
    people, text,
    theme::{self, Tone},
};

/// Said while they are not shown.
pub fn in_short(status: &Status) -> String {
    let mut all = Vec::new();
    if status.humans.len() > 1 {
        all.push(text::plural(status.humans.len() as u64, "person", "people"));
    }
    let online = status.machines.iter().filter(|one| one.online).count();
    all.push(all_rooms::machines(status.machines.len(), online));
    if !status.phones.is_empty() {
        all.push(text::plural(status.phones.len() as u64, "phone", "phones"));
    }
    all.join(" · ")
}

pub fn show(app: &mut App, ui: &mut Ui, status: &Status) {
    kit::block(ui, |ui| humans::show(app, ui, status));
    kit::block(ui, |ui| {
        for machine in &status.machines {
            machine_line(ui, machine);
            if machine.is_this && !status.rooms.is_empty() {
                kit::note(ui, in_rooms(status));
            }
        }
        kit::line(ui, 28.0, |ui| {
            kit::icon(ui, icons::DEVICE_MOBILE, theme::ICON_LIST, Tone::Plain);
            kit::text(ui, "Phones", theme::medium(theme::BODY), None);
            let phones: Vec<_> = status.phones.iter().map(|phone| phone.as_str()).collect();
            kit::faint(
                ui,
                match phones.is_empty() {
                    true => "None".into(),
                    false => phones.join(", "),
                },
            );
        });
        let more = Button::new("Machines").named("Show the machines");
        if ui.add(more).clicked() {
            app.go(View::Machines);
        }
        if status.machines.len() == 1 {
            kit::note(ui, overview::ALONE);
        }
    });
    kit::block(ui, |ui| roles::main(app, ui, status));
}

fn machine_line(ui: &mut Ui, machine: &MachineInfo) {
    kit::line(ui, 28.0, |ui| {
        let glyph = machine_icon(machine.is_this);
        kit::icon(ui, glyph, theme::ICON_LIST, Tone::Plain);
        kit::right(ui, |ui| {
            match machine.online {
                true => kit::badge(ui, icons::CHECK_CIRCLE, "Online", Tone::Good),
                false => kit::badge(ui, icons::WIFI_SLASH, "Offline", Tone::Plain),
            };
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                // Its version is on its page, and a phone has no room for it here.
                let is_small = theme::is_small(ui);
                let rest = if is_small { 72.0 } else { 190.0 };
                people::named(ui, machine, theme::medium(theme::BODY), rest);
                let agents = text::plural(machine.agents.len() as u64, "agent", "agents");
                kit::faint(ui, agents);
                if let Some(facts) = machine.facts.as_ref().filter(|_| !is_small) {
                    let version = text::one_line(&facts.version, 40);
                    kit::faint(ui, format!("murmur {version}"));
                }
            });
        });
    });
}

/// The other machines do not say in which rooms they are.
pub fn in_rooms(status: &Status) -> String {
    let rooms: Vec<_> = status.rooms.iter().map(|room| room.name.as_str()).collect();
    format!("In rooms: {}", text::one_line(&rooms.join(", "), 200))
}
