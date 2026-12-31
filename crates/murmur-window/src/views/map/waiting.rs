//! Moves that wait for a machine that is off, or that it did not do.

use eframe::egui::Ui;
use murmur_core::Address;
use murmur_proto::{ControlAsk, Request, WaitingChange};

use super::facts::move_of;
use crate::{
    app::App,
    icons,
    kit::{self, Button},
    moving::request::Moved,
    overlays, text,
    theme::{self, Tone},
};

const WEEK: u64 = 7 * 24 * 3_600_000;

pub fn show(app: &mut App, ui: &mut Ui) {
    let Some(status) = app.model.status.clone() else {
        return;
    };
    let mut all = status
        .waiting
        .iter()
        .filter(|one| move_of(one).is_some())
        .peekable();
    if all.peek().is_none() {
        return;
    }
    kit::section_title(ui, "Moves that wait", |_| {});
    ui.scope(|ui| {
        ui.set_max_width(ui.available_width().min(theme::WIDEST));
        for one in all {
            ui.push_id(&one.id, |ui| line(app, ui, one));
            ui.add_space(8.0);
        }
    });
    ui.add_space(12.0);
}

fn line(app: &mut App, ui: &mut Ui, one: &WaitingChange) {
    let Some((agent, to)) = move_of(one) else {
        return;
    };
    let who = Address {
        agent: agent.clone(),
        machine: one.machine.clone(),
    };
    let (title, room) = (app.model.title(&who), app.room_called(to));
    let is_late = one.problem.is_some() || one.needs_pin;
    let (glyph, tone) = match (&one.problem, is_late) {
        (Some(_), _) => (icons::WARNING, Tone::Warn),
        (None, true) => (icons::CLOCK, Tone::Warn),
        (None, false) => (icons::CLOCK, Tone::Plain),
    };
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        ui.vertical(|ui| {
            ui.set_width(18.0);
            ui.add_space(1.0);
            kit::icon(ui, glyph, 18.0, tone);
        });
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            let name = format!("{title} moves to {room}");
            kit::text(ui, name, theme::medium(theme::BODY), None);
            match &one.problem {
                Some(problem) => overlays::failure_lines(ui, problem),
                None if one.needs_pin => {
                    kit::details(
                        ui,
                        "murmur was started again, so it needs your PIN once more.",
                    );
                }
                None => {
                    let until = text::exact(one.since + WEEK);
                    let until = until.split(',').next().unwrap_or(&until);
                    let words = format!(
                        "{} is offline. This happens when it is back, until {until}.",
                        one.machine
                    );
                    kit::details(ui, words);
                }
            }
            kit::controls(ui, |ui| {
                let blocked = app.model.blocked();
                let word = match one.problem {
                    Some(_) => "Try again",
                    None => "Enter the PIN",
                };
                if is_late && ui.add(Button::new(word).blocked(blocked)).clicked() {
                    app.move_waiting(title.clone(), room, one);
                }
                let name = format!("Take back the move of {title}");
                let back = Button::new("Take back").named(&name).blocked(blocked);
                if ui.add(back).clicked() {
                    let ask = ControlAsk::TakeBack { id: one.id.clone() };
                    app.act(Moved::TakeBack(title).into(), Request::Control(ask));
                }
            });
        });
    });
}
