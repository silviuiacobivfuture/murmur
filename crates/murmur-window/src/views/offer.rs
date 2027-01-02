//! Once, when it is time: may the other machines of the Human work on this one? The one yes
//! is on the sheet, and "Not now" ends the question for good.

use eframe::egui::{Align, Label, Layout, RichText, Ui};
use murmur_core::Label as Name;
use murmur_proto::{Area, ControlAsk, Request};

use super::home;
use crate::{
    action::Action,
    app::App,
    icons,
    kit::{self, Button},
    overlays::permit,
    theme::{self, Tone},
};

/// This machine, if it is time to ask.
fn this(app: &App) -> Option<Name> {
    let status = app.model.status.as_ref().filter(|one| one.offers_permits);
    let mut machines = status.iter().flat_map(|status| &status.machines);
    machines.find(|one| one.is_this).map(|one| one.name.clone())
}

pub fn is_made(app: &App) -> bool {
    this(app).is_some()
}

pub fn show(app: &mut App, ui: &mut Ui) {
    let Some(this) = this(app) else {
        return;
    };
    let blocked = app.model.blocked();
    kit::line(ui, 24.0, |ui| {
        kit::icon(ui, icons::LOCK_OPEN, theme::ICON_LIST, Tone::Accent);
        let title = RichText::new("Work here from your other machines?");
        ui.add(Label::new(title.font(theme::medium(theme::BODY))).wrap());
    });
    kit::note(
        ui,
        format!(
            "Your other machines and your phone can then set {this}, start agents on it and open \
             a terminal. You choose which of the three."
        ),
    );
    kit::controls(ui, |ui| {
        let choose = Button::new("Choose what they may do").primary();
        if ui.add(choose.blocked(blocked)).clicked() {
            permit::open_for(app, &this, &Area::ALL);
        }
        if ui.add(Button::new("Not now").blocked(blocked)).clicked() {
            app.act(Action::NotNow, Request::Control(ControlAsk::NotNow));
        }
    });
    ui.add_space(home::AFTER);
}

/// What has to be done before the values can be shown.
pub(super) fn first(app: &App, ui: &mut Ui, name: &str, about: &str) -> bool {
    let button = Button::new(name).icon(icons::LOCK_OPEN);
    let mut is_clicked = false;
    kit::controls(ui, |ui| {
        kit::right(ui, |ui| {
            is_clicked = ui.add(button.blocked(app.model.blocked())).clicked();
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                kit::note(ui, about);
            });
        });
    });
    is_clicked
}
