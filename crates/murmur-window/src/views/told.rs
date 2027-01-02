//! Once after an update: the yes for starts on this machine now also starts a lead.

use eframe::egui::{Label, RichText, Ui};
use murmur_core::Label as Name;
use murmur_proto::{Request, StartAsk};

use super::home;
use crate::{
    action::Action,
    app::App,
    icons,
    kit::{self, Button},
    theme::{self, Tone},
};

/// This machine, if the Human was not told yet.
fn this(app: &App) -> Option<Name> {
    let status = app.model.status.as_ref();
    let status = status.filter(|one| one.roles.tells_starts);
    let mut machines = status.iter().flat_map(|status| &status.machines);
    machines.find(|one| one.is_this).map(|one| one.name.clone())
}

pub fn is_due(app: &App) -> bool {
    this(app).is_some()
}

/// Returns whether it asks something.
pub fn show(app: &mut App, ui: &mut Ui) -> bool {
    let Some(this) = this(app) else {
        return false;
    };
    let blocked = app.model.blocked();
    kit::line(ui, 24.0, |ui| {
        kit::icon(ui, icons::CROWN, theme::ICON_LIST, Tone::Accent);
        let title = RichText::new(format!("murmur can start a lead on {this} by itself"));
        ui.add(Label::new(title.font(theme::medium(theme::BODY))).wrap());
    });
    kit::note(
        ui,
        format!(
            "You allowed that a Claude may start on {this}. With this version, the permission does \
             more: if a room has no lead, murmur also starts one there. It uses your Claude plan. \
             If you turn it off, you also cannot start agents there from your other machines."
        ),
    );
    kit::controls(ui, |ui| {
        let keep = Button::new("Keep").primary();
        if ui.add(keep.blocked(blocked)).clicked() {
            app.act(Action::KeepStarts, Request::Start(StartAsk::Keep));
        }
        if ui.add(Button::new("Turn off").blocked(blocked)).clicked() {
            let request = Request::AllowStart { allowed: false };
            app.act(Action::AllowStart(this.clone(), false), request);
        }
    });
    ui.add_space(home::AFTER);
    true
}
