//! What can be set for one machine, and when it warns.

use eframe::egui::{Align, Label, Layout, RichText, Ui, vec2};
use murmur_core::MachineId;
use murmur_proto::{ApprovalOf, MachineAsk, MachineInfo, MachineTopic, Request, WarningLimits};

use crate::{
    action::Action,
    app::App,
    icons,
    kit::{self, Button, Checked, segmented},
    machines::words::percent,
    text,
    theme::{self, Tone},
    views::{fleet, limits, machines::NARROW, policies, room_people},
};

pub(super) fn show(app: &mut App, ui: &mut Ui, machine: &MachineInfo) {
    if !machine.online {
        let words = "Offline. Changes apply when it is back";
        kit::badge(ui, icons::WIFI_SLASH, words, Tone::Plain);
    }
    policies::of_machine(app, ui, machine);
    if !machine.is_foreign {
        limits::rules::lines(app, ui, &ApprovalOf::Machine(machine.name.clone()));
    }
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
    fleet::too_old_part(app, ui, machine);
    if let Some(status) = app.model.status.as_ref().filter(|_| machine.is_this)
        && !status.rooms.is_empty()
    {
        kit::note(ui, room_people::in_rooms(status));
    }
    super::afar_more::waiting(app, ui, machine);
    let known = app.gauges(machine.id).filter(|one| one.failure.is_none());
    if app.silent(machine).is_none()
        && let Some(limits) = known.and_then(|known| known.limits.clone())
    {
        warn(app, ui, machine, &limits);
    }
    if app.silent(machine).is_none() {
        super::afar::show(app, ui, machine);
    }
    if !machine.is_this {
        crate::views::backup::lost(app, ui, &machine.name);
    }
}

fn warn(app: &mut App, ui: &mut Ui, machine: &MachineInfo, limits: &WarningLimits) {
    ui.add_space(4.0);
    super::title(ui, "Warn me");
    let room = text::size(limits.disk_bytes);
    let about = format!("Less than this is free, and less than {room}.");
    let mut new = limits.clone();
    let heat = [(true, "On".to_owned()), (false, "Off".to_owned())];
    let mut is_changed = false;
    let name = "When a disk is almost full";
    let disk = (limits.disk, &[50, 100, 200][..]);
    if let Some(disk) = share(app, ui, (machine.id, 0), (name, &about), disk) {
        (new.disk, is_changed) = (disk, true);
    }
    let name = "When little memory is left";
    let about = "Less than this is available.";
    let memory = (limits.memory, &[50, 100][..]);
    if let Some(memory) = share(app, ui, (machine.id, 1), (name, about), memory) {
        (new.memory, is_changed) = (memory, true);
    }
    let about = "A sensor is as hot as the system allows.";
    if let Some(heat) = choice(ui, "When it is too hot", about, &heat, limits.heat) {
        (new.heat, is_changed) = (heat, true);
    }
    if is_changed && app.may_now() {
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

/// Which share is left when murmur warns: one of the usual ones, or another one from 1 to
/// 90 %. `at` is the machine and which of its two shares this is.
fn share(
    app: &mut App,
    ui: &mut Ui,
    (id, at): (MachineId, usize),
    (name, about): (&str, &str),
    (now, usual): (u16, &[u16]),
) -> Option<u16> {
    let typed = app.machines.of(id).shares.get_mut(at)?;
    let mut options: Vec<_> = shares(now, usual);
    options.push((None, "Other".to_owned()));
    let current = typed.is_none().then_some(now);
    match choice(ui, name, about, &options, current) {
        Some(None) => *typed = Some(String::new()),
        Some(chosen) => {
            *typed = None;
            return chosen;
        }
        None => {}
    }
    let text = typed.as_mut()?;
    Checked::new(("share", at), "Percent")
        .hint("1 to 90")
        .show(ui, text);
    let percent = text.trim().trim_end_matches('%').trim().parse::<u16>().ok();
    let percent = percent.filter(|percent| (1..=90).contains(percent));
    let wrong = percent.is_none().then_some("Write a number from 1 to 90");
    let set = Button::new("Warn at this share").blocked(wrong);
    if ui.add(set).clicked() {
        *typed = None;
        return percent.map(|percent| percent * 10);
    }
    None
}

fn shares(now: u16, others: &[u16]) -> Vec<(Option<u16>, String)> {
    let mut all: Vec<_> = others.iter().copied().chain([0, now]).collect();
    all.sort_unstable();
    all.dedup();
    let word = |share| match share {
        0 => "Off".to_owned(),
        share => percent(share),
    };
    all.into_iter()
        .map(|share| (Some(share), word(share)))
        .collect()
}

/// A setting with its choices beside it, or below on a phone.
pub(in crate::views) fn choice<T: Copy + PartialEq>(
    ui: &mut Ui,
    name: &str,
    about: &str,
    options: &[(T, impl AsRef<str>)],
    now: T,
) -> Option<T> {
    let options: Vec<_> = options
        .iter()
        .map(|(one, name)| (*one, name.as_ref()))
        .collect();
    let words = |ui: &mut Ui| words(ui, name, about);
    ui.push_id(name, |ui| {
        if ui.available_width() < NARROW {
            words(ui);
            let chosen = segmented(ui, &options, Some(now));
            ui.add_space(8.0);
            return chosen;
        }
        kit::line(ui, 56.0, |ui| {
            let width = ui.available_width();
            let down = Layout::left_to_right(Align::Center);
            let left = vec2(width - 280.0, 40.0);
            ui.allocate_ui_with_layout(left, down, |ui| {
                ui.set_width(left.x);
                words(ui);
            });
            segmented(ui, &options, Some(now))
        })
    })
    .inner
}

fn words(ui: &mut Ui, name: &str, about: &str) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        kit::text(ui, name, theme::medium(theme::BODY), None);
        let soft = theme::Palette::of(ui).soft;
        let about = RichText::new(about)
            .font(theme::regular(theme::SMALL))
            .color(soft);
        ui.add(Label::new(about).wrap());
    });
}

/// The room for one short button on a phone.
const BUTTON: f32 = 116.0;

/// A setting with a short button at the right.
pub(in crate::views) fn row<T>(
    ui: &mut Ui,
    name: &str,
    about: &str,
    end: impl FnOnce(&mut Ui) -> T,
) -> T {
    if ui.available_width() >= NARROW {
        return ui.push_id(name, |ui| wide(ui, name, about, end)).inner;
    }
    ui.push_id(name, |ui| {
        ui.horizontal(|ui| {
            let size = vec2(ui.available_width() - BUTTON, theme::control(ui));
            let down = Layout::top_down(Align::Min);
            ui.allocate_ui_with_layout(size, down, |ui| {
                ui.set_width(size.x);
                words(ui, name, about);
            });
            kit::right(ui, end)
        })
    })
    .inner
    .inner
}

/// A setting with several buttons at the right, or below it on a phone. The first is
/// the last in the line, where the eye ends. Each has its word and its full name.
pub(super) fn buttons(
    ui: &mut Ui,
    name: &str,
    about: &str,
    all: &[(&str, String)],
) -> Option<usize> {
    let mut pressed = None;
    let mut add = |ui: &mut Ui, index: usize| {
        let (word, named) = &all[index];
        let button = Button::new(word).named(named).tip(named);
        if ui.add(button).clicked() {
            pressed = Some(index);
        }
    };
    ui.push_id(name, |ui| {
        if ui.available_width() < NARROW {
            words(ui, name, about);
            ui.horizontal(|ui| (0..all.len()).rev().for_each(|index| add(ui, index)));
            ui.add_space(8.0);
            return;
        }
        wide(ui, name, about, |ui| {
            (0..all.len()).for_each(|index| add(ui, index));
        });
    });
    pressed
}

fn wide<T>(ui: &mut Ui, name: &str, about: &str, end: impl FnOnce(&mut Ui) -> T) -> T {
    kit::line(ui, 56.0, |ui| {
        kit::right(ui, |ui| {
            let made = end(ui);
            let left = vec2(ui.available_width(), 40.0);
            ui.allocate_ui_with_layout(left, Layout::left_to_right(Align::Center), |ui| {
                ui.set_width(left.x);
                words(ui, name, about);
            });
            made
        })
    })
}
