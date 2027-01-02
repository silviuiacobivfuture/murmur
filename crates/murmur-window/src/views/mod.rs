//! One module for each view.

pub mod agent_about;
pub mod agent_acts;
pub mod all_rooms;
pub mod approvals;
mod around;
pub mod backup;
pub mod begin;
pub mod cards;
pub mod changes;
pub mod choices;
pub mod clipboard;
pub mod commands;
pub mod composer;
mod composer_closed;
pub mod composer_head;
mod composer_phone;
mod composer_words;
pub mod conversations;
pub mod defaults;
pub mod dialogs;
pub mod fields;
pub mod file_line;
pub mod find_here;
pub mod fleet;
pub mod given_cards;
pub mod guests;
pub mod guide;
pub mod home;
pub mod home_rows;
pub mod humans;
pub mod joining;
pub mod lead;
pub mod limits;
mod log;
pub mod log_reading;
mod machine;
pub mod machines;
pub mod map;
pub mod message;
pub mod message_foot;
pub mod message_head;
pub mod message_lines;
pub mod messages;
pub mod mobile;
pub mod more;
pub mod names_offered;
pub mod needs_look;
pub mod nets;
pub mod news;
pub mod no_tasks;
mod offer;
pub mod on_screen;
pub mod other_side;
pub mod overview;
mod own;
pub mod painted;
pub mod pasted;
pub mod pasting;
pub mod persons;
pub mod phone_reach;
pub mod places;
pub mod plane;
pub mod plane_accounts;
pub mod plane_now;
pub mod plane_steps;
mod policies;
pub mod popups;
pub mod questions;
pub mod reach;
pub mod room_about;
pub mod room_agents;
pub mod room_page;
pub mod room_people;
pub mod room_pin;
pub mod room_ready;
pub mod room_state;
pub mod room_tasks;
pub mod router;
mod router_talk;
pub mod runs;
pub mod seek;
pub mod sending;
pub mod serving;
pub mod settings;
pub mod shared;
mod short_flows;
pub mod signs;
pub mod sounds;
pub mod starts;
pub mod storage;
pub mod subagent;
pub mod subagents;
pub mod talk;
pub mod task;
pub mod task_acts;
pub mod task_buttons;
pub mod task_card;
pub mod task_gates;
pub mod task_proof;
pub mod task_proposals;
pub mod task_time;
pub mod tasks;
pub mod texts;
pub mod transfers;
pub mod tuning;
pub mod updates;
pub mod waiting;
pub mod way;
pub mod ways;
mod who_leads;
pub mod why;
pub mod wishes;
pub mod work;
pub mod work_entry;
pub mod work_lines;
pub mod work_list;
pub mod work_talks;
pub mod work_text;
pub mod work_tree;

use eframe::egui::{Align, Layout, Ui, Vec2};

use crate::{
    app::{App, View},
    icons,
    kit::{self, Button, icon_button},
    model::Connection,
    overlays::{Overlay, finder::Finder, problem},
    theme::{self, Tone},
};

pub fn show(app: &mut App, ui: &mut Ui) {
    ui.spacing_mut().item_spacing.y = if theme::is_small(ui) { 8.0 } else { 12.0 };
    ui.push_id(app.view.name(), |ui| match &app.model.status {
        None if app.model.is_online() || app.model.blocked().is_none() => {}
        None if matches!(app.model.connection, Connection::Connecting) => {
            kit::loading(ui, "Connecting to the murmur daemon");
        }
        None => not_connected(app, ui),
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
            View::Machines => machines::show(app, ui),
            View::Log => log::show(app, ui),
            View::Machine => machine::show(app, ui),
            View::More => more::show(app, ui),
            View::Work => work::show(app, ui),
            View::Tasks => tasks::show(app, ui),
            View::Task => task::show(app, ui),
            View::Plane => plane::show(app, ui),
            View::Guide => guide::show(app, ui),
            View::Search => seek::show(app, ui),
            View::Text => texts::show(app, ui),
            View::Shared => shared::show(app, ui),
            View::Router => router_talk::show(app, ui),
            View::Person => persons::show(app, ui),
        },
    });
}

/// Before the first state came there is nothing to show but why.
fn not_connected(app: &App, ui: &mut Ui) {
    let Connection::Offline(failure) = &app.model.connection else {
        return;
    };
    let help = "Everything here comes from it. This window connects by itself when it runs.";
    let title = "The murmur daemon is not answering";
    kit::empty(ui, icons::PLUGS, title, help);
    ui.vertical_centered(|ui| {
        ui.allocate_ui(Vec2::new(440.0_f32.min(ui.available_width()), 0.0), |ui| {
            ui.vertical(|ui| problem::facts(ui, failure));
        });
        ui.add_space(8.0);
        if ui.add(Button::new("Try again").primary()).clicked() {
            app.link.retry();
        }
    });
}

/// Chooses between the views that share a place in the navigation.
pub fn parts(app: &mut App, ui: &mut Ui) {
    let tab = app.view.tab();
    let all = View::ALL.into_iter().filter(|view| view.tab() == tab);
    let parts: Vec<_> = all
        .map(|view| match view == tab {
            true => (view, "Items"),
            false => (view, view.name()),
        })
        .collect();
    if let Some(view) = kit::segmented(ui, &parts, Some(app.view)) {
        app.go(view);
    }
}

/// The title of a view, with what it is about below it and its actions at the
/// right. On a narrow window it also holds the search.
pub fn header(
    app: &mut App,
    ui: &mut Ui,
    title: &str,
    about: &str,
    actions: impl FnOnce(&mut App, &mut Ui),
) {
    header_with(app, ui, about, actions, |_, ui| {
        kit::text(ui, title, theme::bold(theme::TITLE), None);
    });
}

/// The same with a title that does something.
pub fn header_with(
    app: &mut App,
    ui: &mut Ui,
    about: &str,
    actions: impl FnOnce(&mut App, &mut Ui),
    title: impl FnOnce(&mut App, &mut Ui),
) {
    let is_narrow = theme::is_narrow(ui.ctx());
    let whose = is_narrow.then(|| places::whose(app)).flatten();
    let lines = usize::from(whose.is_some()) + usize::from(!about.is_empty());
    kit::line(ui, (32.0 + 18.0 * lines as f32).max(44.0), |ui| {
        kit::right(ui, |ui| {
            if is_narrow {
                ui.spacing_mut().item_spacing.x = 4.0;
                if icon_button(ui, icons::MAGNIFYING_GLASS, "Go to").clicked() {
                    app.overlay = Some(Overlay::Finder(Finder::go_to()));
                }
            }
            actions(app, ui);
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    if lines == 0 {
                        ui.add_space(6.0);
                    }
                    kit::line(ui, 32.0, |ui| title(app, ui));
                    if let Some((name, mark)) = whose {
                        kit::line(ui, 18.0, |ui| places::whose_line(app, ui, &name, mark));
                    }
                    if !about.is_empty() {
                        kit::line(ui, 18.0, |ui| {
                            let small = theme::regular(theme::SMALL);
                            kit::text(ui, about, small, Some(Tone::Plain));
                        });
                    }
                });
            });
        });
    });
}
