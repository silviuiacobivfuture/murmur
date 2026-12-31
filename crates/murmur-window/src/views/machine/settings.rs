//! What can be set for one machine, and when it warns.

use eframe::egui::{Align, Layout, Ui};
use murmur_proto::{MachineAsk, MachineInfo, MachineTopic, Request, WarningLimits};

use crate::{
    action::Action,
    app::App,
    icons,
    kit::{self, segmented},
    machines::words::percent,
    text,
    theme::{self, Tone},
    views::{fleet, machines::NARROW, policies, room_people},
};

pub(super) fn show(app: &mut App, ui: &mut Ui, machine: &MachineInfo) {
    if !machine.online {
        let words = "Offline. Changes apply when it is back";
        kit::badge(ui, icons::WIFI_SLASH, words, Tone::Plain);
    }
    policies::of_machine(app, ui, machine);
    kit::line(ui, 56.0, |ui| {
        kit::right(ui, |ui| {
            fleet::update_button(app, ui, machine);
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    kit::text(ui, "Version", theme::medium(theme::BODY), None);
                    if machine.facts.is_none() && !machine.online {
                        let small = theme::regular(theme::SMALL);
                        let words = "Not known while it is offline";
                        kit::text(ui, words, small, Some(Tone::Plain));
                    }
                    fleet::version(ui, machine);
                });
            });
        });
    });
    if let Some(status) = app.model.status.as_ref().filter(|_| machine.is_this)
        && !status.rooms.is_empty()
    {
        kit::note(ui, room_people::in_rooms(status));
    }
    let known = app.gauges(machine.id).filter(|one| one.failure.is_none());
    if app.silent(machine).is_none()
        && let Some(limits) = known.and_then(|known| known.limits.clone())
    {
        warn(app, ui, machine, &limits);
    }
}

fn warn(app: &mut App, ui: &mut Ui, machine: &MachineInfo, limits: &WarningLimits) {
    ui.add_space(4.0);
    super::title(ui, "Warn me");
    let room = text::size(limits.disk_bytes);
    let about = format!("Less than this is free, and less than {room}.");
    let mut new = limits.clone();
    let disk = shares(limits.disk, &[50, 100, 200]);
    let memory = shares(limits.memory, &[50, 100]);
    let heat = [(true, "On".to_owned()), (false, "Off".to_owned())];
    let mut is_changed = false;
    if let Some(disk) = choice(ui, "When a disk is almost full", &about, &disk, limits.disk) {
        (new.disk, is_changed) = (disk, true);
    }
    let name = "When little memory is left";
    let about = "Less than this is available.";
    if let Some(memory) = choice(ui, name, about, &memory, limits.memory) {
        (new.memory, is_changed) = (memory, true);
    }
    let about = "A sensor is as hot as the system allows.";
    if let Some(heat) = choice(ui, "When it is too hot", about, &heat, limits.heat) {
        (new.heat, is_changed) = (heat, true);
    }
    if is_changed && app.model.blocked().is_none() {
        let ask = MachineAsk {
            machine: Some(machine.name.clone()),
            about: MachineTopic::SetWarnings(new),
        };
        app.act(
            Action::Warnings(machine.name.clone()),
            Request::Machine(ask),
        );
    }
}

fn shares(now: u16, others: &[u16]) -> Vec<(u16, String)> {
    let mut all: Vec<_> = others.iter().copied().chain([0, now]).collect();
    all.sort_unstable();
    all.dedup();
    let word = |share| match share {
        0 => "Off".to_owned(),
        share => percent(share),
    };
    all.into_iter().map(|share| (share, word(share))).collect()
}

/// A setting with its choices beside it, or below on a phone.
fn choice<T: Copy + PartialEq>(
    ui: &mut Ui,
    name: &str,
    about: &str,
    options: &[(T, String)],
    now: T,
) -> Option<T> {
    let options: Vec<_> = options.iter().map(|(one, name)| (*one, name.as_str())).collect();
    let words = |ui: &mut Ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            kit::text(ui, name, theme::medium(theme::BODY), None);
            let small = theme::regular(theme::SMALL);
            kit::text(ui, about, small, Some(Tone::Plain));
        });
    };
    ui.push_id(name, |ui| {
        if ui.available_width() < NARROW {
            words(ui);
            return segmented(ui, &options, Some(now));
        }
        kit::line(ui, 56.0, |ui| {
            let width = ui.available_width();
            let down = Layout::left_to_right(Align::Center);
            let left = eframe::egui::vec2(width - 280.0, 40.0);
            ui.allocate_ui_with_layout(left, down, |ui| {
                ui.set_width(left.x);
                words(ui);
            });
            segmented(ui, &options, Some(now))
        })
    })
    .inner
}
