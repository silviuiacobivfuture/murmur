//! Receive policies: that of a machine for agents without their own, and that of
//! one agent.

use eframe::egui::{Align, Label, Layout, Ui};
use murmur_core::{Label as Name, Policy, PolicySource};
use murmur_proto::{AgentInfo, MachineInfo, Request, Scope};

use crate::{
    action::Action,
    app::App,
    icons,
    kit::{self, Select},
    look,
    model::{self, MachinePolicy, machine_policy},
    outbox::Change,
    theme::{self, Palette, Tone},
};

/// Room for the menu beside its words.
const MENU: f32 = 160.0;

/// The setting of a machine, which counts for its agents without their own.
pub fn of_machine(app: &mut App, ui: &mut Ui, machine: &MachineInfo) {
    let reach = model::policy_reach(machine);
    let font = theme::regular(theme::SMALL);
    let width = ui.available_width() - MENU;
    let color = Palette::of(ui).soft;
    let about = ui.painter().layout(reach.to_owned(), font, color, width);
    let height = (about.size().y + 26.0).max(theme::control(ui));
    kit::line(ui, height, |ui| {
        kit::right(ui, |ui| {
            let (current, word) = match machine_policy(machine) {
                MachinePolicy::Set(policy) => (Some(Some(policy)), look::policy(policy).word),
                MachinePolicy::Inherited => (Some(None), "Default (Ask)".into()),
                MachinePolicy::Unknown => (None, "Choose".into()),
            };
            menu(app, ui, machine, None, current, &word);
            waiting(app, ui, machine, None);
            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                kit::text(ui, "Receive policy", theme::medium(theme::BODY), None);
                ui.add(Label::new(about));
            });
        });
    });
}

/// The first choice, which returns to what is inherited.
fn inherited(agent: Option<&Name>) -> (&'static str, &'static str) {
    match agent {
        Some(_) => ("Inherit", "Uses the policy of its machine."),
        None => ("Default", "Uses Ask, the built-in policy."),
    }
}

/// A change that an unreachable machine does not know yet.
pub fn waiting(app: &App, ui: &mut Ui, machine: &MachineInfo, agent: Option<&Name>) {
    let Some(waiting) = app.model.outbox.policy(machine.id, agent) else {
        return;
    };
    let word = waiting.map_or(inherited(agent).0.into(), |policy| {
        look::policy(policy).word
    });
    kit::badge(ui, icons::CLOCK, &format!("{word} waiting"), Tone::Warn).on_hover_text(format!(
        "It takes effect when {} is reachable again",
        machine.name
    ));
}

/// The setting of one agent, which counts before all others.
pub fn own(app: &mut App, ui: &mut Ui, machine: &MachineInfo, agent: &AgentInfo) {
    let policy = look::policy(agent.policy.policy).word;
    let own = agent.policy.source == PolicySource::Agent;
    let current = Some(own.then_some(agent.policy.policy));
    let word = match own {
        true => policy.into_owned(),
        false => format!("Inherited ({policy})"),
    };
    menu(app, ui, machine, Some(&agent.name), current, &word);
}

/// Chooses a policy. The first entry returns to what is inherited.
fn menu(
    app: &mut App,
    ui: &mut Ui,
    machine: &MachineInfo,
    agent: Option<&Name>,
    current: Option<Option<Policy>>,
    word: &str,
) {
    let blocked = app.model.blocked();
    let inherit = inherited(agent);
    let policies = [Policy::Ask, Policy::Auto, Policy::Inbox, Policy::Block];
    let policies: Vec<_> = std::iter::once(None).chain(policies.map(Some)).collect();
    let options: Vec<_> = policies
        .iter()
        .map(|policy| match policy {
            None => (inherit.0.to_owned(), inherit.1.to_owned()),
            Some(policy) => {
                let about = look::explain_policy(*policy);
                (look::policy(*policy).word.into_owned(), about.to_owned())
            }
        })
        .collect();
    // All menus look alike, so a screen reader needs to hear whose it is.
    let whose = agent.map_or(machine.name.to_string(), |agent| {
        format!("{agent}@{}", machine.name)
    });
    let select = Select {
        id: "policy",
        name: &format!("Receive policy for {whose}: {word}"),
        word,
        blocked,
    };
    let current = current.and_then(|now| policies.iter().position(|policy| *policy == now));
    let chosen = select.show(ui, &options, current);
    let Some(policy) = chosen.map(|chosen| policies[chosen]) else {
        return;
    };
    let (scope, whose) = match agent {
        Some(agent) => {
            let address = murmur_core::Address {
                agent: agent.clone(),
                machine: machine.name.clone(),
            };
            let whose = address.to_string();
            (Scope::Agent(address), whose)
        }
        None => (
            Scope::Machine(machine.name.clone()),
            machine.name.to_string(),
        ),
    };
    let change = Change::Policy {
        machine: machine.id,
        agent: agent.cloned(),
        policy,
        whose,
    };
    app.act(Action::Change(change), Request::SetPolicy { scope, policy });
}
