//! What a room needs before it can work: the menus to choose a lead and a worker,
//! and the button to add agents.

use eframe::egui::Ui;
use murmur_core::Address;
use murmur_proto::{Request, Status, WorkRole};

use super::fields::SELECT;
use crate::{
    action::Action,
    app::App,
    icons,
    kit::{Button, Select},
};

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
