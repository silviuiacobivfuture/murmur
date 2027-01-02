//! The agents on a machine with what they and their programs use, and the largest
//! programs there.

use std::collections::HashMap;

use eframe::egui::{Align, Id, Layout, Ui, vec2};
use murmur_proto::{AgentInfo, AgentLoad, Known, MachineInfo, NEW_AGENT, Process};

use crate::{
    app::App,
    icons,
    kit::{self, Button, Row},
    look,
    machines::words::{missing_words, percent},
    model, names, text,
    theme::{self, Palette, Tone},
    views::{fleet, joining, machines},
};

/// How many programs are listed.
const PROGRAMS: usize = 10;

pub(super) fn show(app: &mut App, ui: &mut Ui, machine: &MachineInfo) {
    let known = app.gauges(machine.id);
    let known = known.filter(|_| app.silent(machine).is_none());
    let is_new = known.is_none_or(|known| known.live.is_none() && known.failure.is_none());
    let is_awaited = is_new && app.silent(machine).is_none();
    let live = known.and_then(|known| known.live.as_ref());
    let specs = known.and_then(|known| known.specs.as_ref());
    let loads = live.and_then(|live| live.agents.value());
    let loads: HashMap<_, AgentLoad> = loads
        .into_iter()
        .flatten()
        .map(|load| (load.agent.clone(), load.clone()))
        .collect();
    let why = live.and_then(|live| match &live.agents {
        Known::Missing(why) => Some(missing_words(*why, "the load of agents", specs)),
        Known::Is(_) => None,
    });
    let programs = live.map(|live| match &live.processes {
        Known::Is(all) => Ok(all.iter().take(PROGRAMS).cloned().collect::<Vec<_>>()),
        Known::Missing(why) => Err(missing_words(*why, "the programs", specs)),
    });
    if machine.agents.is_empty() {
        kit::note(ui, "No agent of this room is on this machine.");
        joining::begin(app, ui, Some(machine));
    }
    let is_tall = app.silent(machine).is_none() && why.is_none();
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        // Always in the order of the room: with each new value another one would be under
        // the pointer.
        for agent in &machine.agents {
            line(app, ui, machine, agent, (loads.get(&agent.name), is_tall));
        }
    });
    if let Some(why) = why {
        kit::note(ui, why);
    }
    more(app, ui, machine);
    if is_awaited {
        let all = PROGRAMS as f32 * (28.0 + ui.spacing().item_spacing.y);
        ui.add_space(8.0);
        super::title(ui, "Largest programs");
        kit::held(ui, all - ui.spacing().item_spacing.y, |_| {});
    }
    if let Some(programs) = programs {
        ui.add_space(8.0);
        super::title(ui, "Largest programs");
        match programs {
            Ok(all) => all.iter().for_each(|one| program(ui, one)),
            Err(why) => {
                kit::note(ui, why);
            }
        }
    }
}

/// Moves one to another room, and brings those in that murmur does not know yet. Both are
/// done in the sheets that are there for it.
fn more(app: &mut App, ui: &mut Ui, machine: &MachineInfo) {
    let blocked = app.model.blocked();
    let away = (!machine.online).then(|| format!("{} is offline", machine.name));
    let names = machine.agents.iter();
    let names: Vec<_> = names
        .map(|agent| (model::title(agent).to_owned(), agent.name.to_string()))
        .collect();
    // They do not fit beside each other on a phone.
    ui.horizontal_wrapped(|ui| {
        if !names.is_empty() {
            let moves = kit::Select {
                id: "move from machine",
                name: "Move an agent of this machine to another room",
                word: "Move an agent",
                blocked,
            };
            if let Some(index) = moves.show(ui, &names, None) {
                let who = names::address(machine, &machine.agents[index]);
                app.open_move(Some(who), None);
            }
        }
        if names.is_empty() {
            return;
        }
        let start = Button::new(NEW_AGENT).icon(icons::PLUS);
        if ui.add(start.blocked(blocked.or(away.as_deref()))).clicked() {
            app.new_agent_on(Some(machine.name.clone()));
        }
        let add = Button::new("Add Claude sessions").icon(icons::ROBOT);
        if ui.add(add.blocked(blocked.or(away.as_deref()))).clicked() {
            app.choose_members_of(machine.name.clone());
        }
    });
}

fn program(ui: &mut Ui, program: &Process) {
    let amount = |ui: &mut Ui, word: String, font, tone| {
        let end = Layout::right_to_left(Align::Center);
        ui.allocate_ui_with_layout(vec2(72.0, 28.0), end, |ui| {
            ui.set_width(72.0);
            kit::text(ui, word, font, tone);
        });
    };
    kit::line(ui, 28.0, |ui| {
        kit::right(ui, |ui| {
            let regular = theme::regular(theme::BODY);
            amount(ui, text::size(program.memory), regular, Some(Tone::Plain));
            amount(ui, percent(program.cpu), theme::medium(theme::BODY), None);
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let name = text::one_line(&program.name, 60);
                kit::text(ui, name, theme::regular(theme::BODY), None);
                if let Some(agent) = &program.agent {
                    let small = theme::regular(theme::SMALL);
                    kit::text(ui, agent.as_str(), small, Some(Tone::Agent));
                }
            });
        });
    });
}

/// The way to the page of an agent, where everything is done to it.
fn line(
    app: &mut App,
    ui: &mut Ui,
    machine: &MachineInfo,
    agent: &AgentInfo,
    (load, is_tall): (Option<&AgentLoad>, bool),
) {
    let address = names::address(machine, agent);
    let title = model::title(agent);
    let state = look::agent_of(machine, agent);
    let is_leaving = app.model.outbox.is_leaving(machine.id, &agent.name);
    let named = Some(agent.name.to_string()).filter(|name| *name != title);
    let uses = load.map(|load| {
        let programs = text::plural(u64::from(load.processes), "program", "programs");
        let memory = text::size(load.memory);
        format!(
            "{} of the processor, {memory}, {programs}",
            percent(load.cpu)
        )
    });
    let about = named.into_iter().chain([state.word.to_string()]);
    let about: Vec<_> = about.chain(uses).collect();
    let row = Row {
        id: Id::unique(("agent of machine", &address)),
        height: if is_tall { 64.0 } else { 56.0 },
        selected: false,
        bleed: kit::PADDING,
        name: &format!("Open {title}, {address}, {}", about.join(", ")),
    };
    let pressed = kit::row(ui, &row, |ui| {
        kit::icon(ui, state.icon, theme::ICON_LIST, state.tone);
        kit::right(ui, |ui| {
            kit::leads(ui);
            if is_leaving {
                kit::badge(ui, icons::CLOCK, "Removal waiting", Tone::Warn);
            }
            if app.model.is_lead(&address) {
                fleet::lead_badge(ui);
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.add_space(if is_tall && load.is_none() { 12.0 } else { 8.0 });
                    kit::text(ui, title, theme::medium(theme::BODY), None);
                    let small = theme::regular(theme::SMALL);
                    kit::text(ui, about.join(" · "), small, Some(Tone::Plain));
                    if let Some(load) = load {
                        ui.add_space(5.0);
                        let share = f32::from(load.cpu) / 1000.0;
                        let (width, color) = (ui.available_width(), Palette::of(ui).accent);
                        machines::bar(ui, ui.cursor().min, width, (share, color));
                        ui.add_space(5.0);
                    }
                });
            });
        });
    });
    if pressed.clicked() {
        app.open_about(address);
    }
}

/// Those of another Human, to look at only.
pub(super) fn theirs(app: &App, ui: &mut Ui, machine: &MachineInfo) {
    for agent in &machine.agents {
        let address = names::address(machine, agent);
        kit::controls(ui, |ui| {
            kit::text(ui, model::title(agent), theme::medium(theme::BODY), None);
            if app.model.is_lead(&address) {
                fleet::lead_badge(ui);
            }
            let small = theme::medium(theme::SMALL);
            kit::text(ui, address.to_string(), small, Some(Tone::Plain));
        });
    }
}
