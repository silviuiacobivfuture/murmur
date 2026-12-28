//! One module for each view.

pub mod approvals;
pub mod begin;
pub mod cards;
pub mod choices;
pub mod clipboard;
pub mod composer;
pub mod conversations;
pub mod dialogs;
pub mod fleet;
pub mod home;
pub mod home_rows;
pub mod humans;
pub mod joining;
pub mod machines;
pub mod message;
pub mod messages;
pub mod mobile;
pub mod nets;
pub mod orchestrator;
pub mod overview;
pub mod pasting;
pub mod places;
pub mod popups;
pub mod questions;
pub mod roles;
pub mod sending;
pub mod settings;
pub mod storage;
pub mod takeovers;
pub mod talk;
pub mod teams;
pub mod transfers;
pub mod waiting;
pub mod waiting_line;
pub mod work;
pub mod work_entry;
pub mod work_lines;
pub mod work_list;
pub mod work_talks;
pub mod work_text;
pub mod work_tree;

use eframe::egui::{Align, Layout, Ui};

use crate::{
    app::{App, View},
    icons, kit,
    theme::{self, Tone},
};

pub fn show(app: &mut App, ui: &mut Ui) {
    ui.push_id(app.view.name(), |ui| match &app.model.status {
        None if app.model.is_online() || app.model.blocked().is_none() => {}
        None if matches!(app.model.connection, crate::model::Connection::Connecting) => {
            kit::loading(ui, "Connecting to the murmur daemon");
        }
        None => kit::empty(
            ui,
            icons::PLUGS,
            "The murmur daemon is not answering",
            "Everything here comes from it. Follow the fix above; this window connects \
             by itself as soon as the daemon runs.",
        ),
        Some(status) if status.session.is_none() => {
            kit::empty(
                ui,
                icons::LAPTOP,
                "This machine is not in a session yet",
                "A session connects your machines and their agents. Run `murmur setup` in a \
                 terminal to create or join one. This window then fills in by itself.",
            );
            ui.vertical_centered(|ui| places::accept(app, ui));
        }
        Some(_) => match app.view {
            View::Home => home::show(app, ui),
            View::Agents => overview::show(app, ui),
            View::Messages => conversations::show(app, ui),
            View::Teams => teams::show(app, ui),
            View::Clipboard => clipboard::show(app, ui),
            View::Transfers => transfers::show(app, ui),
            View::Settings => settings::show(app, ui),
            View::Work => work::show(app, ui),
        },
    });
}

/// Chooses between the views that share a place in the navigation.
pub fn parts(app: &mut App, ui: &mut Ui) {
    let tab = app.view.tab();
    let parts: Vec<_> = View::ALL
        .into_iter()
        .filter(|view| view.tab() == tab)
        .map(|view| (view, view.icon(), view.name()))
        .collect();
    if let Some(view) = kit::segmented(ui, &parts, Some(app.view)) {
        app.go(view);
    }
}

/// The title line of a view, with its actions at the right.
pub fn header(ui: &mut Ui, title: &str, about: &str, actions: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.set_height(theme::control(ui));
        kit::right(ui, |ui| {
            actions(ui);
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                kit::text(ui, title, theme::bold(theme::TITLE), None);
                kit::text(ui, about, theme::regular(theme::BODY), Some(Tone::Plain));
            });
        });
    });
    ui.add_space(4.0);
}
