//! Removes the lead from the room. The Human says in the same step who leads next, so the
//! room is not without one by accident.

use eframe::egui::{ScrollArea, Ui};
use murmur_core::Address;
use murmur_proto::{AgentStatus, NextLead, Request};

use super::{
    Next,
    new_agent::Leads,
    parts::{Choice, choice},
};
use crate::{
    action::Action,
    app::App,
    icons,
    kit::{self, Button},
    model, names,
    outbox::Change,
    theme,
    views::serving,
};

#[derive(Debug, Clone, PartialEq, Eq)]
enum Then {
    Agent(Address),
    /// A new one, which the next sheet asks about.
    New,
    Nobody,
}

pub struct Dismiss {
    agent: Address,
    then: Option<Then>,
}

/// Those of the Human that run now, with their titles.
pub(crate) fn others(app: &App, but: &Address) -> Vec<(Address, String)> {
    let mut all = Vec::new();
    let status = app.model.status.iter();
    for machine in status.flat_map(|status| serving::own(status)) {
        for agent in machine.agents.iter().filter(|_| machine.online) {
            let address = names::address(machine, agent);
            if agent.status != AgentStatus::Offline && address != *but {
                all.push((address, model::title(agent)));
            }
        }
    }
    all
}

/// Takes an agent out of the room.
pub(crate) fn remove(app: &mut App, agent: Address, next: Option<NextLead>) {
    let mut machines = app.model.status.iter().flat_map(|status| &status.machines);
    let Some(machine) = machines.find(|one| one.name == agent.machine) else {
        return;
    };
    let action = Action::Change(Change::Dismiss {
        machine: machine.id,
        agent: agent.agent.clone(),
    });
    app.act(action, Request::DismissAgent { agent, next });
}

impl Dismiss {
    pub fn new(agent: Address) -> Self {
        Self { agent, then: None }
    }

    pub fn show(&mut self, app: &mut App, ui: &mut Ui) -> Next {
        if super::title(ui, &format!("Remove {} from the room?", self.agent)) {
            return Next::Close;
        }
        kit::note(
            ui,
            "It is the lead. It gets no more messages, and has no role or project here any more. \
             Its Claude session keeps running and can join again.",
        );
        ui.add_space(8.0);
        kit::text(ui, "Who leads next?", theme::medium(theme::BODY), None);
        let others = others(app, &self.agent);
        let below = theme::control(ui) + 24.0;
        ScrollArea::vertical()
            .max_height((ui.available_height() - below).max(160.0))
            .show(ui, |ui| self.choices(ui, &others));
        ui.add_space(8.0);
        let blocked = app.model.blocked();
        let blocked = blocked.or(self.then.is_none().then_some("Choose who leads next"));
        let label = match &self.then {
            Some(Then::New) => "Go on",
            _ => "Remove agent",
        };
        let mut next = Next::Stay;
        kit::controls(ui, |ui| {
            kit::right(ui, |ui| {
                let go = Button::new(label).blocked(blocked);
                let go = match &self.then {
                    Some(Then::New) => go.primary(),
                    _ => go.danger(),
                };
                if ui.add(go).clicked() {
                    next = self.go(app);
                }
                if ui.add(Button::new("Cancel")).clicked() {
                    next = Next::Close;
                }
            });
        });
        next
    }

    fn choices(&mut self, ui: &mut Ui, others: &[(Address, String)]) {
        let all = others.iter().map(|(agent, title)| {
            let about = format!("{agent}. It leads from now on.");
            (
                Then::Agent(agent.clone()),
                icons::ROBOT,
                title.clone(),
                about,
            )
        });
        let new = (
            Then::New,
            icons::PLUS,
            "Start a new lead".to_owned(),
            "You choose where. It gets a summary of what was going on.".to_owned(),
        );
        let nobody = (
            Then::Nobody,
            icons::PROHIBIT,
            "Nobody for now".to_owned(),
            "Nobody gives out work here, and murmur asks no more.".to_owned(),
        );
        for (then, glyph, title, about) in all.chain([new, nobody]) {
            let one = Choice {
                id: ("next lead", title.clone(), about.clone()),
                is_on: self.then.as_ref() == Some(&then),
                can: true,
                glyph,
                title: &title,
                about: &about,
            };
            if choice(ui, one) {
                self.then = Some(then);
            }
        }
    }

    fn go(&self, app: &mut App) -> Next {
        let next = match self.then.clone() {
            None => return Next::Stay,
            Some(Then::New) => {
                let leads = Leads {
                    removes: Some(self.agent.clone()),
                };
                app.new_lead(leads);
                return Next::Close;
            }
            Some(Then::Agent(agent)) => NextLead::Agent(agent),
            Some(Then::Nobody) => NextLead::Nobody,
        };
        remove(app, self.agent.clone(), Some(next));
        Next::Close
    }
}
