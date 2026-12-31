//! One module for each view.

pub mod agent_about;
pub mod all_rooms;
pub mod approvals;
pub mod begin;
pub mod cards;
pub mod changes;
pub mod choices;
pub mod clipboard;
pub mod composer;
pub mod conversations;
pub mod defaults;
pub mod dialogs;
pub mod fields;
pub mod fleet;
pub mod guide;
pub mod home;
pub mod home_rows;
pub mod humans;
pub mod joining;
pub mod lead;
pub mod machines;
pub mod message;
pub mod messages;
pub mod mobile;
pub mod needs_look;
pub mod nets;
pub mod no_tasks;
pub mod other_side;
pub mod overview;
pub mod pasting;
pub mod places;
pub mod plane;
pub mod plane_now;
pub mod plane_steps;
pub mod popups;
pub mod questions;
pub mod reach;
pub mod roles;
pub mod room_about;
pub mod room_agents;
pub mod room_page;
pub mod room_people;
pub mod room_pin;
pub mod room_ready;
pub mod room_state;
pub mod room_tasks;
pub mod router;
pub mod sending;
pub mod settings;
pub mod storage;
pub mod takeovers;
pub mod talk;
pub mod task;
pub mod task_acts;
pub mod task_card;
pub mod tasks;
pub mod transfers;
pub mod updates;
pub mod waiting;
pub mod waiting_line;
pub mod why;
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
    icons,
    kit::{self, icon_button},
    overlays::{Overlay, finder::Finder},
    theme::{self, Tone},
};

pub fn show(app: &mut App, ui: &mut Ui) {
    ui.spacing_mut().item_spacing.y = if theme::is_small(ui) { 8.0 } else { 12.0 };
    ui.push_id(app.view.name(), |ui| match &app.model.status {
        None if app.model.is_online() || app.model.blocked().is_none() => {}
        None if matches!(app.model.connection, crate::model::Connection::Connecting) => {
            kit::loading(ui, "Connecting to the murmur daemon");
        }
        None => kit::empty(
            ui,
            icons::PLUGS,
            "The murmur daemon is not answering",
            "Everything here comes from it. Follow the fix above. This window connects by \
             itself when the daemon runs.",
        ),
        Some(status) if status.room.is_none() => {
            kit::empty(
                ui,
                icons::LAPTOP,
                "This machine is not in a room yet",
                "A room connects your machines and their agents. Create one, or join the one of \
                 another machine.",
            );
            all_rooms::begin(app, ui);
        }
        Some(_) => match app.view {
            View::Home => home::show(app, ui),
            View::Agents => overview::show(app, ui),
            View::Messages => conversations::show(app, ui),
            View::Clipboard => clipboard::show(app, ui),
            View::Transfers => transfers::show(app, ui),
            View::Settings => settings::show(app, ui),
            View::Rooms => all_rooms::show(app, ui),
            View::Work => work::show(app, ui),
            View::Tasks => tasks::show(app, ui),
            View::Task => task::show(app, ui),
            View::Plane => plane::show(app, ui),
            View::Guide => guide::show(app, ui),
        },
    });
}

/// Chooses between the views that share a place in the navigation. `fills` makes
/// it as wide as what is below.
pub fn parts(app: &mut App, ui: &mut Ui, fills: bool) {
    let tab = app.view.tab();
    let parts: Vec<_> = View::ALL
        .into_iter()
        .filter(|view| view.tab() == tab)
        .map(|view| (view, view.icon(), view.name()))
        .collect();
    let chosen = match fills {
        true => kit::segmented_wide(ui, &parts, Some(app.view)),
        false => kit::segmented(ui, &parts, Some(app.view)),
    };
    if let Some(view) = chosen {
        app.go(view);
    }
}

/// The title line of a view, with its actions at the right. On a small window it
/// also holds what the navigation has elsewhere.
pub fn header(
    app: &mut App,
    ui: &mut Ui,
    title: &str,
    about: &str,
    actions: impl FnOnce(&mut App, &mut Ui),
) {
    let left = Layout::left_to_right(Align::Center);
    let small = theme::is_small(ui);
    let height = if small { 44.0 } else { 36.0 };
    kit::line(ui, height, |ui| {
        kit::right(ui, |ui| {
            actions(app, ui);
            if !small {
                ui.with_layout(left, |ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    kit::text(ui, title, theme::bold(theme::TITLE), None);
                    kit::text(ui, about, theme::regular(theme::BODY), Some(Tone::Plain));
                });
                return;
            }
            ui.spacing_mut().item_spacing.x = 4.0;
            if icon_button(ui, icons::MAGNIFYING_GLASS, "Go to").clicked() {
                app.overlay = Some(Overlay::Finder(Finder::go_to()));
            }
            crate::shell::lock(app, ui, true);
            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                kit::line(ui, 24.0, |ui| {
                    kit::text(ui, title, theme::bold(theme::TITLE), None);
                });
                kit::line(ui, 20.0, |ui| places::below(app, ui, about));
            });
        });
    });
}
