//! Whether a room can work by itself, and what to press if it cannot. Below it,
//! who leads and what happens when the lead is away.

use eframe::egui::{Align, Layout, Ui};
use murmur_core::Address;
use murmur_proto::{Lack, Request, Status, WorkRole};

use super::{fields::SELECT, roles};
use crate::{
    action::Action,
    app::App,
    icons,
    kit::{self, Button, Select},
    look, people,
    theme::{self, Tone},
};

pub fn show(app: &mut App, ui: &mut Ui, status: &Status) {
    kit::card(ui, |ui| {
        ready(app, ui, status);
        kit::divider(ui);
        lead(app, ui, status);
    });
    roles::settings(app, ui, status);
}

fn ready(app: &mut App, ui: &mut Ui, status: &Status) {
    let lacks = &status.settings.lacks;
    if lacks.is_empty() {
        kit::controls(ui, |ui| {
            kit::badge(ui, icons::CHECK_CIRCLE, "Ready", Tone::Good);
        });
        kit::note(ui, "It has a lead and at least one worker.");
        return;
    }
    kit::controls(ui, |ui| {
        kit::badge(ui, icons::WARNING, "Not ready", Tone::Warn);
    });
    for lack in lacks {
        kit::note(
            ui,
            match lack {
                Lack::Lead => "It needs a lead, which splits up the work and gives it out.",
                Lack::Worker => {
                    "It needs a worker, which does the tasks. The lead does not count as one."
                }
            },
        );
    }
    kit::note(ui, "Until then the lead gives out no tasks. You still can.");
    ui.horizontal_wrapped(|ui| {
        if lacks.contains(&Lack::Lead) {
            choose_lead(app, ui, "Choose the lead", "Choose the lead", None);
        }
        if lacks.contains(&Lack::Worker) {
            choose_worker(app, ui, status);
        }
        add_agents(app, ui);
    });
}

pub fn add_agents(app: &mut App, ui: &mut Ui) {
    let add = Button::new("Add agents").icon(icons::ROBOT);
    if ui.add(add.blocked(app.model.blocked())).clicked() {
        app.choose_members();
    }
}

/// The agents of this Human, except one.
fn own(app: &App, except: Option<&Address>) -> Vec<Address> {
    let agents = app.model.settings().map_or(&[][..], |now| &now.agents);
    let agents = agents.iter().map(|one| &one.agent);
    let agents = agents.filter(|agent| Some(*agent) != except);
    agents.cloned().collect()
}

/// A menu with agents to choose one from, unless there are none.
fn choose(
    app: &App,
    ui: &mut Ui,
    (word, name): (&str, &str),
    agents: &[Address],
    blocked: Option<&str>,
) -> Option<Address> {
    if agents.is_empty() {
        return None;
    }
    let options: Vec<_> = agents
        .iter()
        .map(|agent| (app.model.title(agent), agent.to_string()))
        .collect();
    let menu = Select {
        id: name,
        name,
        word,
        width: SELECT.min(ui.available_width()),
        blocked,
    };
    let chosen = menu.show(ui, &options, None)?;
    agents.get(chosen).cloned()
}

pub fn choose_lead(app: &mut App, ui: &mut Ui, word: &str, name: &str, now: Option<&Address>) {
    let guest = app.model.guest();
    let blocked = app.model.blocked().or(guest.as_deref());
    let agents = own(app, now);
    if let Some(agent) = choose(app, ui, (word, name), &agents, blocked) {
        app.act(Action::Lead(agent.clone()), Request::SetLead { agent });
    }
}

pub fn choose_worker(app: &mut App, ui: &mut Ui, status: &Status) {
    let agents = own(app, status.lead.as_ref());
    let blocked = app.model.blocked();
    let words = ("Choose a worker", "Choose a worker");
    let Some(agent) = choose(app, ui, words, &agents, blocked) else {
        return;
    };
    let work = app.model.work_of(&agent);
    let mut roles = work.map_or(Vec::new(), |work| work.roles.clone());
    roles.push(WorkRole::Worker);
    app.set_roles(agent, roles);
}

fn lead(app: &mut App, ui: &mut Ui, status: &Status) {
    let lead = status.lead.as_ref();
    kit::controls(ui, |ui| {
        kit::right(ui, |ui| {
            if lead.is_some() {
                choose_lead(app, ui, "Change", "Change the lead", lead);
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                kit::text(ui, "Lead", theme::medium(theme::BODY), None);
                let Some(lead) = lead else {
                    kit::faint(ui, "Nobody");
                    return;
                };
                let named = app.model.named_fully(lead);
                kit::agent_name(ui, &named, theme::bold(theme::BODY), "");
                if let Some((machine, agent)) = app.model.agent(lead) {
                    let look = look::agent(agent.status, machine.online);
                    kit::badge(ui, look.icon, &look.word, look.tone);
                    people::badge(ui, machine);
                }
            });
        });
    });
}
