//! What to say when there is no agent to write to: how one joins.

use eframe::egui::{FontId, Layout, Ui, Vec2};
use murmur_core::Recipient;
use murmur_proto::MachineInfo;

use crate::{
    icons,
    kit::{self, Button, icon_button},
    model::Model,
    people, theme,
};

/// Why a search did not lead to an agent.
#[derive(Debug, PartialEq, Eq)]
pub enum Missing {
    /// The room has no agents at all.
    Agents,
    /// Only machines have this name, and no agent has joined on them.
    On(String),
    Name,
}

/// `matched` is what the search found.
pub fn missing(model: &Model, query: &str, matched: &[Recipient]) -> Option<Missing> {
    let is_agent = |found: &Recipient| matches!(found, Recipient::Agent(_));
    let query = query.trim().to_lowercase();
    // People write a machine's name like a group's.
    let name = query.trim_start_matches('@');
    if !name.is_empty() && !matched.iter().any(is_agent) {
        let machines = model.status.iter().flat_map(|status| &status.machines);
        let names: Vec<_> = machines
            .filter(|machine| machine.agents.is_empty() && machine.name.as_str().contains(name))
            .map(|machine| format!("{}{}", machine.name, people::of(people::other(machine))))
            .collect();
        if !names.is_empty() {
            return Some(Missing::On(names.join(" or ")));
        }
    }
    if model.agents().next().is_none() {
        return Some(Missing::Agents);
    }
    matched.is_empty().then_some(Missing::Name)
}

/// What to type in Claude Code to join the room that is shown. The first
/// room would get the agent if no other was named.
pub fn command(model: &Model) -> String {
    let status = model.status.as_ref();
    let shared = status.filter(|status| status.rooms.len() > 1);
    match shared.and_then(|status| status.room.as_ref()) {
        Some(room) => format!("/murmur in {room}"),
        None => "/murmur".into(),
    }
}

/// Returns whether to start a new one.
#[must_use]
pub fn explain(ui: &mut Ui, missing: &Missing, join: &str) -> bool {
    let (title, place) = match missing {
        Missing::Name => {
            kit::note(ui, "Nobody here has this name.");
            return false;
        }
        Missing::Agents => (
            "No agent has joined yet".to_owned(),
            "Or bring in a Claude. On its machine:".to_owned(),
        ),
        Missing::On(names) => (
            format!("No agent has joined on {names}"),
            format!("Or bring in a Claude. On {names}:"),
        ),
    };
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        kit::text(ui, &title, theme::medium(theme::BODY), None).on_hover_text(&title);
        let start = Button::new("New agent").icon(icons::ROBOT).primary();
        let pressed = ui.add(start).clicked();
        kit::note(
            ui,
            "You choose the machine, the folder, and a window or the background.",
        );
        kit::note(ui, place);
        step(ui, "1. Open a terminal and run `claude`.", "claude");
        step(ui, &format!("2. Type {join} in it."), join);
        kit::note(ui, "It then appears here.");
        step(
            ui,
            "If Claude does not know /murmur, run `murmur plugin install` on that machine. Then \
             start claude again.",
            "murmur plugin install",
        );
        pressed
    })
    .inner
}

/// An instruction with a button that copies its command.
fn step(ui: &mut Ui, text: &str, command: &str) {
    ui.horizontal_top(|ui| {
        let width =
            (ui.available_width() - theme::control(ui) - ui.spacing().item_spacing.x).max(0.0);
        let down = Layout::top_down(eframe::egui::Align::Min);
        ui.allocate_ui_with_layout(Vec2::new(width, 0.0), down, |ui| {
            ui.set_width(width);
            ui.add_space((theme::control(ui) - 20.0) / 2.0);
            kit::note(ui, text);
        });
        if icon_button(ui, icons::COPY, &format!("Copy {command}")).clicked() {
            ui.ctx().copy_text(command.to_owned());
        }
    });
}

/// A command in a field, with a button that copies it. Returns whether that was pressed.
pub fn command_line(ui: &mut Ui, command: &str) -> bool {
    let mut is_pressed = false;
    kit::well(ui, |ui| {
        kit::controls(ui, |ui| {
            kit::right(ui, |ui| {
                let copy = icon_button(ui, icons::COPY, &format!("Copy {command}"));
                is_pressed = copy.clicked();
                ui.with_layout(Layout::left_to_right(eframe::egui::Align::Center), |ui| {
                    ui.add_space(10.0);
                    kit::text(ui, command, FontId::monospace(theme::SMALL), None)
                        .on_hover_text(command);
                });
            });
        });
    });
    is_pressed
}

/// The same in short, for a machine that is named already.
pub fn hint(machine: &MachineInfo, join: &str) -> String {
    if let Some(human) = people::other(machine) {
        return format!(
            "No agent of {human} has joined here yet. {human} types {join} in each Claude \
             session that should take part."
        );
    }
    let which = if machine.is_this { "this" } else { "that" };
    format!(
        "No agent has joined yet. Open a terminal on {which} machine, run `claude`. Then type \
         {join} in it."
    )
}
