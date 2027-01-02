//! What to show when there is no agent to write to: how one starts or joins.

use eframe::egui::{FontId, Layout, Ui, Vec2};
use murmur_core::{Label, Recipient};
use murmur_proto::{ADD_CLAUDE, MachineInfo, NEW_AGENT, StartLack};

use super::serving;
use crate::{
    app::App,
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
    /// Only machines have this name, and no agent has joined on them. With the first one.
    On(String, Label),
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
        let empty: Vec<_> = machines
            .filter(|machine| machine.agents.is_empty() && machine.name.as_str().contains(name))
            .collect();
        if let Some(first) = empty.first() {
            let named =
                |one: &&MachineInfo| format!("{}{}", one.name, people::of(people::other(one)));
            let names: Vec<_> = empty.iter().map(named).collect();
            return Some(Missing::On(names.join(" or "), first.name.clone()));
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

pub fn explain(app: &mut App, ui: &mut Ui, missing: &Missing) {
    let (title, machine) = match missing {
        Missing::Name => {
            kit::note(ui, "Nobody here has this name.");
            return;
        }
        Missing::Agents => ("No agent has joined yet".to_owned(), None),
        Missing::On(names, first) => (format!("No agent has joined on {names}"), Some(first)),
    };
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        kit::text(ui, &title, theme::medium(theme::BODY), None).on_hover_text(&title);
        let status = app.model.status.clone();
        let all = status.iter().flat_map(|status| &status.machines);
        let machine = machine.and_then(|name| all.clone().find(|one| one.name == *name));
        begin(app, ui, machine);
    });
}

/// The ways to an agent, the shortest one first: start one, add a Claude that is open, and
/// behind a button what can be typed. `machine` is where it is to be, if that is known.
pub fn begin(app: &mut App, ui: &mut Ui, machine: Option<&MachineInfo>) {
    ui.push_id(("begin an agent", machine.map(|one| one.id)), |ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        if let Some(owner) = machine.and_then(people::other) {
            kit::note(ui, format!("Only {owner} starts agents there."));
            let word = format!("Ask {owner} for an agent");
            let ask = Button::new(&word).icon(icons::PLUS);
            if ui.add(ask.blocked(app.model.blocked())).clicked() {
                app.new_agent_on(machine.map(|one| one.name.clone()));
            }
            return;
        }
        let status = app.model.status.clone();
        let own = status.iter().flat_map(|status| serving::own(status));
        let lacking: Vec<_> = match machine {
            Some(one) => one_lack(one).into_iter().collect(),
            None => {
                let all: Vec<_> = own.map(|one| (one, StartLack::of(one))).collect();
                // One that can is enough.
                match all.iter().any(|(_, lack)| lack.is_none()) {
                    true => Vec::new(),
                    false => all
                        .into_iter()
                        .filter_map(|(one, lack)| Some((one, lack?)))
                        .collect(),
                }
            }
        };
        let why = lacking.first().map(|(one, lack)| lack.words(&one.name));
        ui.horizontal_wrapped(|ui| {
            let start = Button::new(NEW_AGENT).icon(icons::PLUS);
            // Beside several machines, the one for all of them is the main one.
            let start = match machine {
                Some(_) => start,
                None => start.primary(),
            };
            let full = machine.map(|one| format!("{NEW_AGENT} on {}", one.name));
            let start = match &full {
                Some(full) => start.named(full),
                None => start,
            };
            let start = start.blocked(app.model.blocked().or(why.as_deref()));
            if ui.add(start).clicked() {
                app.new_agent_on(machine.map(|one| one.name.clone()));
            }
            let add = Button::new(ADD_CLAUDE).small();
            let add = add.blocked(
                app.model.blocked().or(why
                    .as_deref()
                    .filter(|_| machine.is_some_and(|one| !one.online))),
            );
            if ui.add(add).clicked() {
                match machine {
                    Some(one) => app.choose_members_of(one.name.clone()),
                    None => app.choose_members(),
                }
            }
        });
        for (one, lack) in lacking {
            lack_line(app, ui, one, lack);
        }
        others(app, ui);
    });
}

fn one_lack(machine: &MachineInfo) -> Option<(&MachineInfo, StartLack)> {
    Some((machine, StartLack::of(machine)?))
}

/// Why nothing can start on a machine, with the way out in one press.
pub fn lack_line(app: &mut App, ui: &mut Ui, machine: &MachineInfo, lack: StartLack) {
    kit::note(ui, lack.words(&machine.name));
    if let Some(copy) = lack.copy() {
        if command_line(ui, copy) {
            ui.ctx().copy_text(copy.to_owned());
            app.notices.done("Copied. Paste it there".into(), None);
        }
        return;
    }
    let status = app.model.status.clone();
    let mut own = status.iter().flat_map(|status| serving::own(status));
    if let Some(other) = own.find(|one| StartLack::of(one).is_none()) {
        let word = format!("Start one on {}", other.name);
        let start = Button::new(&word).icon(icons::PLUS);
        if ui.add(start.blocked(app.model.blocked())).clicked() {
            app.new_agent_on(Some(other.name.clone()));
        }
    }
}

/// What can be typed instead. It is the last way, so it is closed at first.
fn others(app: &App, ui: &mut Ui) {
    let id = ui.scope_id().with("other ways");
    let mut is_open = ui.data(|data| data.get_temp::<bool>(id)).unwrap_or(false);
    let glyph = match is_open {
        true => icons::CARET_DOWN,
        false => icons::CARET_RIGHT,
    };
    if ui
        .add(Button::new("Other ways").icon(glyph).small())
        .clicked()
    {
        is_open = !is_open;
        ui.data_mut(|data| data.insert_temp(id, is_open));
    }
    if !is_open {
        return;
    }
    let join = command(&app.model);
    step(ui, "1. Open a terminal there and run `claude`.", "claude");
    step(ui, &format!("2. Type {join} in it."), &join);
    kit::note(ui, "It then appears here.");
    step(
        ui,
        "If Claude does not know /murmur, run `murmur plugin install` on that machine. Then \
         start claude again.",
        "murmur plugin install",
    );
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
