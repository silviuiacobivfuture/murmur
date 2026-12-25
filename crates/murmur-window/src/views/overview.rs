//! Machines and what their agents are doing.

use std::sync::Arc;

use eframe::egui::{Align, Id, Layout, Rect, Ui, UiBuilder, Vec2};
use murmur_core::Recipient;
use murmur_proto::{AgentInfo, AgentStatus, MachineInfo, Status};

use super::fleet;
use crate::{
    app::App,
    icons,
    kit::{self, Button, Row, icon_button, row},
    look, model, names,
    overlays::{Overlay, finder::Finder, rename::Rename},
    text,
    theme::{self, Palette, Tone},
};

const COLUMN: f32 = 400.0;
const ALONE: &str = "Only this machine is in the session. To add another, install murmur there and \
    run `murmur setup`. It finds this session and asks for its password.";

pub fn show(app: &mut App, ui: &mut Ui) {
    let Some(status) = app.model.status.clone() else {
        return;
    };
    let agents: Vec<_> = status
        .machines
        .iter()
        .flat_map(|m| m.agents.iter().map(move |a| (m, a)))
        .collect();
    let working = agents
        .iter()
        .filter(|(machine, agent)| machine.online && agent.status == AgentStatus::Working)
        .count();
    let about = format!(
        "{} on {}, {working} working",
        text::plural(agents.len() as u64, "agent", "agents"),
        text::plural(status.machines.len() as u64, "machine", "machines"),
    );
    super::header(ui, "Overview", &about, |ui| {
        let write = Button::new("New message")
            .icon(icons::PLUS)
            .primary()
            .tip("Ctrl+N");
        if ui.add(write).clicked() {
            app.overlay = Some(Overlay::Finder(Finder::write()));
        }
    });
    kit::column(ui, "overview", f32::INFINITY, |ui| {
        machines(app, ui, &status);
        if status.machines.len() == 1 {
            kit::note(ui, ALONE);
        }
    });
}

/// Fills the columns evenly: each card goes to the shortest one.
fn machines(app: &mut App, ui: &mut Ui, status: &Arc<Status>) {
    let gap = 12.0;
    let width = ui.available_width();
    let count = ((width + gap) / (COLUMN + gap)).floor().clamp(1.0, 3.0);
    let column = (width - gap * (count - 1.0)) / count;
    let top = ui.cursor().min;
    let mut bottoms = vec![top.y; count as usize];
    for machine in &status.machines {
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
        let used = ui.scope_builder(
            UiBuilder::new().id_salt(machine.id.0).max_rect(place),
            |ui| kit::card(ui, |ui| card(app, ui, machine)),
        );
        bottoms[shortest] = used.response.rect.bottom() + gap;
    }
    let bottom = bottoms.into_iter().fold(top.y, f32::max);
    ui.expand_to_include_rect(Rect::from_min_max(
        top,
        eframe::egui::pos2(top.x + width, bottom),
    ));
}

fn card(app: &mut App, ui: &mut Ui, machine: &MachineInfo) {
    ui.spacing_mut().item_spacing.y = 4.0;
    kit::line(ui, theme::CONTROL, |ui| {
        let glyph = if machine.is_this {
            icons::DESKTOP
        } else {
            icons::LAPTOP
        };
        kit::icon(ui, glyph, 20.0, Tone::Plain);
        kit::right(ui, |ui| {
            match machine.online {
                true => kit::badge(ui, icons::CHECK_CIRCLE, "Online", Tone::Good),
                false => kit::badge(ui, icons::WIFI_SLASH, "Offline", Tone::Bad),
            };
            if icon_button(ui, icons::PENCIL_SIMPLE, "Rename this machine").clicked() {
                app.overlay = Some(Overlay::Rename(Rename::new(machine)));
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                kit::heading(ui, machine.name.as_str()).on_hover_text(machine.name.as_str());
            });
        });
    });
    kit::faint(ui, facts(machine));
    ui.add_space(4.0);
    if machine.agents.is_empty() {
        kit::divider(ui);
        ui.add_space(4.0);
        kit::note(
            ui,
            if machine.is_this {
                "No agents yet. Run /murmur in a Claude Code session on this machine to add it."
            } else {
                "No agents yet. Run /murmur in a Claude Code session on that machine to add it."
            },
        );
    }
    for agent in &machine.agents {
        kit::divider(ui);
        agent_row(app, ui, machine, agent);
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

fn agent_row(app: &mut App, ui: &mut Ui, machine: &MachineInfo, agent: &AgentInfo) {
    let address = names::address(machine, agent);
    let title = model::title(agent);
    let state = look::agent(agent.status, machine.online);
    let policy = look::policy(agent.policy.policy);
    let running = fleet::subagents(machine, agent);
    let name = format!("{title}, {address}, {}", state.word);
    let line = Row {
        id: Id::unique(("agent", &address)),
        height: if running.is_some() { 90.0 } else { 72.0 },
        selected: false,
        bleed: 10.0,
        name: &name,
    };
    let lasting = text::span(agent.since, text::now());
    let activity = match text::one_line(&agent.activity, 200) {
        activity if activity.is_empty() => match agent.status {
            AgentStatus::Working => "Working".to_owned(),
            _ => "Nothing to report".to_owned(),
        },
        activity => activity,
    };
    let contents = |ui: &mut Ui| {
        kit::icon(ui, state.icon, 18.0, state.tone).on_hover_text(state.word);
        kit::right(ui, |ui| {
            let about = format!(
                "{} {}",
                look::explain_policy(agent.policy.policy),
                format_args!("This is {}.", look::source(agent.policy))
            );
            kit::badge(ui, policy.icon, policy.word, policy.tone).on_hover_text(about);
            if app.model.is_orchestrator(&address) {
                kit::badge(ui, icons::CROWN, "Orchestrator", Tone::Accent)
                    .on_hover_text(look::ORCHESTRATOR);
            }
            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.add_space(9.0);
                kit::text(ui, title, theme::medium(theme::BODY), None);
                kit::faint(ui, address.to_string());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;
                    let small = theme::regular(theme::SMALL);
                    let doing = format!("{} for {lasting}", state.word);
                    kit::text(ui, doing, theme::medium(theme::SMALL), Some(state.tone));
                    kit::text(ui, format!("· {activity}"), small, Some(Tone::Plain));
                });
                if let Some(running) = &running {
                    let running = format!("Subagents: {running}");
                    let small = theme::regular(theme::SMALL);
                    kit::text(ui, running, small, Some(Tone::Accent));
                }
            });
        });
    };
    let response = row(ui, &line, contents);
    drop_target(app, ui, response.rect, &Recipient::Agent(address.clone()));
    let teams = app.model.teams_of(&address);
    let teams: Vec<_> = teams.iter().map(|team| format!("@{team}")).collect();
    let hint = |ui: &mut Ui| {
        ui.set_max_width(400.0);
        kit::note(ui, activity);
        kit::faint(
            ui,
            format!("Folder: {}", text::one_line(&agent.folder, 200)),
        );
        for one in fleet::subagent_list(machine, agent) {
            kit::faint(ui, format!("Subagent: {one}"));
        }
        if !teams.is_empty() {
            kit::faint(ui, format!("Teams: {}", teams.join(", ")));
        }
        kit::faint(ui, "Press Enter or click to write to it");
    };
    let response = match app.drag.active {
        true => response,
        false => response.on_hover_ui(hint),
    };
    if response.clicked() {
        app.open(Recipient::Agent(address));
    }
}

/// Marks an area where files can be dropped for somebody.
pub fn drop_target(app: &mut App, ui: &Ui, area: Rect, to: &Recipient) {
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
