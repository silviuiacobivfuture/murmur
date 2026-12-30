//! What the list of tasks says without any task, and while the lead gives out none,
//! each with the one thing to do then.

use eframe::egui::Ui;
use murmur_proto::Status;

use super::tasks::new_task;
use crate::{
    app::{App, View},
    board::Listed,
    icons,
    kit::{self, Button},
    people,
    theme::Palette,
};

/// Why the lead gives out nothing, and the way to change it.
pub fn not_ready(app: &mut App, ui: &mut Ui, status: &Status) {
    let Some(lacks) = people::lacks(status) else {
        return;
    };
    kit::notice(ui, Palette::of(ui).warn, |ui| {
        kit::note(
            ui,
            format!(
                "The room is not ready: it needs {lacks}. The lead gives out no tasks until then."
            ),
        );
        if ui.add(Button::new("Open the room")).clicked() {
            app.open_section(ui.ctx(), "ready");
        }
    });
}

/// What the list says without any task, and the one thing to do then.
pub fn none(app: &mut App, ui: &mut Ui, is_on: bool, count: usize) {
    let is_filtered = app.board.listed != Listed::Open || app.board.project.is_some();
    let below = |ui: &mut Ui, contents: &mut dyn FnMut(&mut Ui)| {
        ui.add_space(4.0);
        ui.vertical_centered(|ui| contents(ui));
    };
    if app.model.status.as_ref().is_none_or(|s| s.plane.is_none()) {
        kit::empty(
            ui,
            icons::CHECK_SQUARE,
            "Tasks are off",
            "With tasks, you write what you want, and your agents share the work. The list is \
             kept in Plane, a program for projects that you or your company runs.",
        );
        below(ui, &mut |ui| {
            if ui.add(Button::new("Connect Plane").primary()).clicked() {
                app.go(View::Plane);
            }
        });
    } else if !is_on {
        let is_off = app.model.settings().is_some_and(|now| !now.tasks);
        let (title, help) = match is_off {
            true => (
                "Tasks are off in this room",
                "Turn them on, and give your agents a project.",
            ),
            false => (
                "No agent has a project yet",
                "Your agents get tasks from the project that you give them.",
            ),
        };
        kit::empty(ui, icons::CHECK_SQUARE, title, help);
        below(ui, &mut |ui| {
            if ui.add(Button::new("Open the room").primary()).clicked() {
                app.open_section(ui.ctx(), "tasks");
            }
        });
    } else if app.board.listed == Listed::Closed && app.board.closed.is_none() {
        kit::loading(ui, "Loading tasks");
    } else if is_filtered && (count > 0 || app.board.listed != Listed::Open) {
        kit::empty(
            ui,
            icons::CHECK_SQUARE,
            "No such tasks",
            "No task fits what you chose above.",
        );
        below(ui, &mut |ui| {
            if ui.add(Button::new("Show all")).clicked() {
                (app.board.listed, app.board.project) = (Listed::Open, None);
            }
        });
    } else {
        kit::empty(
            ui,
            icons::CHECK_SQUARE,
            "No open tasks",
            "Write what you want to have. The lead gives it to an agent.",
        );
        below(ui, &mut |ui| new_task(app, ui, Button::new("New task")));
    }
}
