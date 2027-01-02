//! Machines and what their agents are doing.

use std::sync::Arc;

use eframe::egui::{Align, Id, Label, Layout, Rect, RichText, Ui, UiBuilder, Vec2};
use murmur_core::{Address, Recipient};
use murmur_proto::{AgentInfo, AgentStatus, MachineInfo, Status};

use super::{fleet, joining, starts};
use crate::{
    app::App,
    icons,
    kit::{self, Button, Row, row},
    look, model, moving, names,
    overlays::{Overlay, finder::Finder},
    people, text,
    theme::{self, Actor, Palette, Tone},
};

const COLUMN: f32 = 420.0;
const FIRST: &str = "An agent is a Claude that works in a folder of one of your machines. Start \
                     the first one from here, or from your phone.";
pub const ALONE: &str = "Only this machine is in the room. To add another, install murmur there and \
    run `murmur setup`. It finds this machine and asks for your murmur password.";

pub fn show(app: &mut App, ui: &mut Ui) {
    let Some(status) = app.model.status.clone() else {
        return;
    };
    let agents: Vec<_> = status
        .machines
        .iter()
        .flat_map(|m| m.agents.iter().map(move |a| (m, a)))
        .collect();
    let count = |is: fn(&MachineInfo, &AgentInfo) -> bool| {
        let all = agents.iter();
        all.filter(|(machine, agent)| is(machine, agent)).count()
    };
    let working = count(|machine, agent| look::agent_of(machine, agent).tone == Tone::Agent);
    let stopped = count(|machine, agent| look::stopped(machine, agent).is_some());
    let mut about = format!(
        "{}, {working} working",
        text::plural(agents.len() as u64, "agent", "agents"),
    );
    if stopped > 0 {
        about.push_str(&format!(", {stopped} stopped"));
    }
    let small = theme::is_narrow(ui.ctx());
    super::header(app, ui, "Agents", &about, |app, ui| {
        new_agent(app, ui, small);
    });
    kit::column(ui, "overview", f32::INFINITY, |ui| {
        let has_projects = app
            .model
            .settings()
            .is_some_and(|all| !all.projects.is_empty());
        let by_project = has_projects && app.prefs.by_project;
        if has_projects {
            let options = [(false, "By machine"), (true, "By project")];
            let chosen = ui.scope(|ui| kit::segmented(ui, &options, Some(by_project)));
            if let Some(chosen) = chosen.inner {
                app.prefs.by_project = chosen;
                app.save_prefs();
            }
        }
        super::pasting::show(app, ui);
        match by_project {
            true => projects(app, ui, &status),
            false => machines(app, ui, &status),
        }
        if agents.is_empty() {
            kit::note(ui, FIRST);
        } else if status.machines.len() == 1 {
            kit::note(ui, ALONE);
        }
    });
}

/// The button is the same wherever a message can be started.
pub fn new_message(app: &mut App, ui: &mut Ui, icon_only: bool) {
    let write = Button::new("New message").icon(icons::CHAT_TEXT);
    let write = match icon_only {
        true => write.icon_only().tip("New message (N)"),
        false => write.tip("N"),
    };
    if ui.add(write).clicked() {
        app.overlay = Some(Overlay::Finder(Finder::write()));
    }
}

fn new_agent(app: &mut App, ui: &mut Ui, icon_only: bool) {
    let start = Button::new("New agent").icon(icons::PLUS).primary();
    let start = start.blocked(app.model.blocked());
    let start = match icon_only {
        true => start.icon_only().tip("New agent"),
        false => start,
    };
    if ui.add(start).clicked() {
        app.new_agent();
    }
}

fn machines(app: &mut App, ui: &mut Ui, status: &Arc<Status>) {
    columns(ui, &status.machines, |ui, machine| {
        ui.push_id(machine.id.0, |ui| card(app, ui, machine));
    });
}

/// The agents of each project, and those without one at the end.
fn projects(app: &mut App, ui: &mut Ui, status: &Arc<Status>) {
    let all = app.model.settings().map_or(&[][..], |now| &now.projects);
    let named = all
        .iter()
        .map(|one| (Some(one.key.clone()), one.name.clone()));
    let mut cards = Vec::new();
    for (key, name) in named.chain([(None, String::new())]) {
        let all = status.machines.iter();
        let all = all.flat_map(|machine| machine.agents.iter().map(move |agent| (machine, agent)));
        let its: Vec<_> = all
            .filter(|(machine, agent)| {
                let work = app.model.work_of(&names::address(machine, agent));
                work.and_then(|work| work.project.as_ref()) == key.as_ref()
            })
            .collect();
        let starts = status
            .machines
            .iter()
            .any(|one| !starts::open(one).is_empty() || !starts::asked_for(one).is_empty());
        if !its.is_empty() || (key.is_none() && starts) {
            cards.push((key, name, its));
        }
    }
    columns(ui, &cards, |ui, (key, name, its)| {
        ui.push_id(("project", key), |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let glyph = if key.is_some() {
                icons::STACK
            } else {
                icons::ROBOT
            };
            kit::controls(ui, |ui| {
                kit::icon(ui, glyph, theme::ICON_CARD, Tone::Plain);
                kit::heading(ui, key.as_deref().unwrap_or("No project"));
                kit::faint(ui, text::one_line(name, 80));
            });
            ui.add_space(8.0);
            if key.is_none() {
                for machine in &status.machines {
                    starts::rows(app, ui, machine);
                }
            }
            for (machine, agent) in its {
                ui.add_space(4.0);
                agent_row(app, ui, machine, agent);
                ui.add_space(4.0);
            }
        });
    });
}

/// Fills the columns evenly: each card goes to the shortest one.
fn columns<T>(ui: &mut Ui, cards: &[T], mut draw: impl FnMut(&mut Ui, &T)) {
    let gap = 32.0;
    let width = ui.available_width();
    let count = ((width + gap) / (COLUMN + gap)).floor().clamp(1.0, 3.0);
    let column = (width - gap * (count - 1.0)) / count;
    let top = ui.cursor().min;
    let mut bottoms = vec![top.y; count as usize];
    for (index, card) in cards.iter().enumerate() {
        let shortest = bottoms
            .iter()
            .enumerate()
            .min_by(|a, b| a.1.total_cmp(b.1))
            .map_or(0, |(index, _)| index);
        let left = top.x + shortest as f32 * (column + gap);
        let place = Rect::from_min_size(
            eframe::egui::pos2(left, bottoms[shortest]),
            Vec2::new(column, 0.0),
        );
        let used = ui.scope_builder(UiBuilder::new().id_salt(index).max_rect(place), |ui| {
            kit::block(ui, |ui| draw(ui, card))
        });
        bottoms[shortest] = used.response.rect.bottom() + 16.0;
    }
    let bottom = bottoms.into_iter().fold(top.y, f32::max);
    ui.expand_to_include_rect(Rect::from_min_max(
        top,
        eframe::egui::pos2(top.x + width, bottom),
    ));
}

fn card(app: &mut App, ui: &mut Ui, machine: &MachineInfo) {
    ui.spacing_mut().item_spacing.y = 0.0;
    kit::controls(ui, |ui| {
        let glyph = kit::machine_icon(machine.is_this);
        kit::icon(ui, glyph, theme::ICON_CARD, Tone::Plain);
        kit::right(ui, |ui| {
            // Its name is changed in Machines.
            if !machine.online {
                kit::badge(ui, icons::WIFI_SLASH, "Offline", Tone::Plain);
            }
            people::badge(ui, machine);
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                kit::heading(ui, machine.name.as_str()).on_hover_text(machine.name.as_str());
            });
        });
    });
    ui.add_space(2.0);
    kit::faint(ui, facts(machine));
    ui.add_space(12.0);
    starts::rows(app, ui, machine);
    if machine.agents.is_empty() {
        ui.add_space(12.0);
        kit::note(ui, "No agent has joined yet.");
        ui.add_space(6.0);
        joining::begin(app, ui, Some(machine));
    }
    for agent in &machine.agents {
        ui.add_space(4.0);
        agent_row(app, ui, machine, agent);
        ui.add_space(4.0);
    }
}

fn row_height(machine: &MachineInfo, agent: &AgentInfo) -> f32 {
    match fleet::subagents(machine, agent) {
        Some(_) => 94.0,
        None => 76.0,
    }
}

fn facts(machine: &MachineInfo) -> String {
    let mut facts = Vec::new();
    if machine.is_this {
        facts.push("This machine".to_owned());
    } else if let Some(micros) = machine.round_trip_micros.filter(|_| machine.online) {
        facts.push(format!("Latency {}", text::latency(micros)));
    } else if !machine.online {
        facts.push("Reconnects by itself".into());
    }
    if machine.queued > 0 {
        let queued = text::plural(machine.queued.into(), "message", "messages");
        facts.push(format!("{queued} queued for it"));
    }
    if facts.is_empty() {
        facts.push("Latency not measured yet".into());
    }
    facts.join(" · ")
}

/// Where an agent works and what it does there.
pub fn place_of(app: &App, address: &Address, agent: &AgentInfo) -> Vec<String> {
    let mut place = Vec::new();
    if !agent.folder.is_empty() {
        place.push(format!("Folder: {}", text::one_line(&agent.folder, 200)));
    }
    if let Some(work) = app.model.work_of(address) {
        if !work.roles.is_empty() {
            let roles: Vec<_> = work.roles.iter().map(|role| role.word()).collect();
            place.push(format!("Roles: {}", roles.join(", ")));
        }
        place.extend(work.project.iter().map(|key| format!("Project: {key}")));
    }
    place
}

fn agent_row(app: &mut App, ui: &mut Ui, machine: &MachineInfo, agent: &AgentInfo) {
    let address = names::address(machine, agent);
    let title = model::title(agent);
    let state = look::agent_of(machine, agent);
    let reach = app.model.reach(&address, agent);
    let policy = look::policy(reach.policy);
    let running = fleet::subagents(machine, agent);
    let of = people::of(people::other(machine));
    let name = format!("{title}, {address}{of}, {}", state.word);
    let line = Row {
        id: Id::unique(("agent", &address)),
        height: row_height(machine, agent),
        selected: false,
        bleed: kit::PADDING,
        name: &name,
    };
    let doing = text::lasting(&state.word, agent.since, text::now());
    let activity = match text::plain_line(&agent.activity, 200) {
        activity if activity.is_empty() => match agent.status {
            AgentStatus::Working => "Working".to_owned(),
            _ => "Nothing to report".to_owned(),
        },
        activity => activity,
    };
    let contents = |ui: &mut Ui| {
        kit::icon(ui, state.icon, theme::ICON_LIST, state.tone).on_hover_text(state.word);
        kit::right(ui, |ui| {
            let about = format!(
                "{} {}",
                look::explain_policy(reach.policy),
                format_args!("This is {}.", look::source(reach.because))
            );
            kit::badge(ui, policy.icon, &policy.word, policy.tone).on_hover_text(about);
            if app.model.is_lead(&address) {
                fleet::lead_badge(ui);
            }
            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.add_space(9.0);
                kit::text(ui, title, theme::medium(theme::BODY), None);
                let small = theme::medium(theme::SMALL);
                kit::text(ui, format!("{address}{of}"), small, Some(Tone::Plain));
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;
                    let small = theme::regular(theme::SMALL);
                    kit::text(
                        ui,
                        doing,
                        theme::medium(theme::SMALL),
                        Some(quiet(state.tone)),
                    );
                    let faint = Palette::of(ui).faint;
                    kit::text_in(ui, format!("· {activity}"), small, faint);
                });
                if let Some(running) = &running {
                    let running = format!("Subagents: {running}");
                    let running = RichText::new(running).font(theme::regular(theme::SMALL));
                    let color = Palette::of(ui).actor(Actor::Subagent);
                    ui.add(Label::new(running.color(color)).truncate());
                }
            });
        });
    };
    let response = row(ui, &line, contents);
    drop_target(app, ui, response.rect, &Recipient::Agent(address.clone()));
    let place = place_of(app, &address, agent);
    let hint = |ui: &mut Ui| {
        ui.set_max_width(400.0);
        kit::note(ui, activity);
        for one in fleet::subagent_list(machine, agent) {
            kit::faint(ui, format!("Subagent: {one}"));
        }
        for line in place {
            kit::faint(ui, line);
        }
        kit::faint(ui, "Press Enter or click for its settings");
    };
    let response = match app.is_dragging() {
        true => response,
        false => response.on_hover_ui(hint),
    };
    if response.clicked() {
        app.open_about(address);
    }
}

/// Only work stands out, since being idle needs nobody.
fn quiet(tone: Tone) -> Tone {
    match tone {
        Tone::Agent => Tone::Agent,
        _ => Tone::Plain,
    }
}

/// Marks an area where files can be dropped for somebody.
pub fn drop_target(app: &mut App, ui: &Ui, area: Rect, to: &Recipient) {
    if let Recipient::Agent(who) = to {
        moving::agent_shown(ui, area, who);
    }
    let over = app
        .drag
        .position
        .is_some_and(|position| area.contains(position) && ui.clip_rect().contains(position));
    if !over {
        return;
    }
    let accent = Palette::of(ui).accent;
    ui.painter().rect_stroke(
        area,
        theme::RADIUS,
        eframe::egui::Stroke::new(2.0, accent),
        eframe::egui::StrokeKind::Inside,
    );
    app.drag.target = Some(to.clone());
}
