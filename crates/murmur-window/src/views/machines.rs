//! One machine in the settings: its name, its agents and their policies.

use eframe::egui::{Align, Layout, Ui};
use murmur_core::{Label as Name, Policy, PolicySource};
use murmur_proto::{AgentInfo, MachineInfo, Request, Scope};

use crate::{
    action::Action,
    app::App,
    icons,
    kit::{self, Button, Select, icon_button_if},
    look,
    model::{self, MachinePolicy, machine_policy},
    names,
    outbox::Change,
    overlays::{Overlay, confirm::Confirm, rename::Rename},
    people,
    theme::{self, Tone},
};

pub const NARROW: f32 = 560.0;
const MIDDLE: f32 = 640.0;
/// How wide the menu for a policy is.
const POLICY: f32 = 150.0;

/// From the right end, or from the left if they continue below.
fn machine_buttons(app: &mut App, ui: &mut Ui, machine: &MachineInfo, from_left: bool) {
    let mut buttons = [remove_button, rename_button, super::fleet::update_button];
    if from_left {
        buttons.reverse();
    }
    for button in buttons {
        button(app, ui, machine);
    }
}

fn remove_button(app: &mut App, ui: &mut Ui, machine: &MachineInfo) {
    // The owner of a room can send any machine away.
    if machine.is_foreign && app.model.guest().is_some() {
        return;
    }
    let remove = Button::new("Remove").icon(icons::TRASH);
    let own = "Remove this machine from another one, or leave the room under Rooms";
    let refused = if machine.is_this {
        Some(own)
    } else {
        app.model.blocked()
    };
    if ui.add(remove.blocked(refused)).clicked() {
        app.overlay = Some(Overlay::Confirm(remove_machine(machine)));
    }
}

fn rename_button(app: &mut App, ui: &mut Ui, machine: &MachineInfo) {
    let rename = Button::new("Rename").icon(icons::PENCIL_SIMPLE);
    if !machine.is_foreign && ui.add(rename.blocked(app.model.blocked())).clicked() {
        app.overlay = Some(Overlay::Rename(Rename::new(machine)));
    }
}

pub fn card(app: &mut App, ui: &mut Ui, machine: &MachineInfo) {
    // On a small window the buttons would leave no room for the name.
    let narrow = ui.available_width() < NARROW;
    // On a middle one there is none for the version beside it.
    let below = !narrow && ui.available_width() < MIDDLE;
    let height = if below { 48.0 } else { theme::control(ui) };
    kit::line(ui, height, |ui| {
        let glyph = if machine.is_this {
            icons::DESKTOP
        } else {
            icons::LAPTOP
        };
        kit::icon(ui, glyph, theme::ICON_CARD, Tone::Plain);
        kit::right(ui, |ui| {
            if !narrow {
                machine_buttons(app, ui, machine, false);
            }
            let name = |ui: &mut Ui| {
                kit::heading(ui, machine.name.as_str());
                people::badge(ui, machine);
                let place = match (machine.is_this, machine.online) {
                    (true, _) => "This machine",
                    (_, true) => "Online",
                    _ if machine.is_foreign => "Offline",
                    (_, false) => "Offline. Changes apply when it is back",
                };
                kit::faint(ui, place);
            };
            if below {
                ui.with_layout(Layout::top_down(Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    kit::line(ui, 24.0, name);
                    super::fleet::version(ui, machine);
                });
                return;
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                name(ui);
                super::fleet::version(ui, machine);
            });
        });
    });
    if narrow {
        ui.horizontal_wrapped(|ui| machine_buttons(app, ui, machine, true));
    }
    if let Some(status) = app.model.status.as_ref().filter(|_| machine.is_this)
        && !status.rooms.is_empty()
    {
        kit::note(ui, super::room_people::in_rooms(status));
    }
    kit::divider(ui);
    if let Some(name) = people::other(machine) {
        kit::note(
            ui,
            format!("Only {name} decides about policies, restarts and updates here."),
        );
        return theirs(app, ui, machine);
    }
    kit::controls(ui, |ui| {
        kit::right(ui, |ui| {
            let (current, word) = match machine_policy(machine) {
                MachinePolicy::Set(policy) => (Some(Some(policy)), look::policy(policy).word),
                MachinePolicy::Inherited => (Some(None), "Default (Ask)".into()),
                MachinePolicy::Unknown => (None, "Choose".into()),
            };
            policy_menu(app, ui, machine, None, current, &word, POLICY);
            policy_waiting(app, ui, machine, None);
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                kit::text(ui, "Receive policy", theme::medium(theme::BODY), None);
                kit::faint(ui, model::policy_reach(machine));
            });
        });
    });
    for agent in &machine.agents {
        kit::divider(ui);
        // The lines are taller than what is in them.
        let less = if narrow { 0.0 } else { -5.0 };
        ui.add_space(less);
        let guess = if narrow { 100.0 } else { 40.0 };
        kit::lazily(ui, &agent.name, guess, |ui| {
            agent_line(app, ui, machine, agent, narrow);
        });
        ui.add_space(less);
    }
}

fn agent_line(app: &mut App, ui: &mut Ui, machine: &MachineInfo, agent: &AgentInfo, narrow: bool) {
    let address = names::address(machine, agent);
    let who = |ui: &mut Ui| {
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            kit::text(ui, model::title(agent), theme::medium(theme::BODY), None);
            let small = theme::medium(theme::SMALL);
            kit::text(ui, address.to_string(), small, Some(Tone::Plain));
        });
    };
    if narrow {
        kit::line(ui, 28.0, |ui| {
            kit::right(ui, |ui| {
                agent_badges(app, ui, machine, agent);
                who(ui);
            });
        });
        kit::controls(ui, |ui| {
            kit::right(ui, |ui| agent_buttons(app, ui, machine, agent, true));
        });
        return;
    }
    let height = theme::pressable(ui, 40.0);
    kit::line(ui, height, |ui| {
        kit::right(ui, |ui| {
            agent_buttons(app, ui, machine, agent, false);
            who(ui);
        });
    });
}

fn agent_badges(app: &App, ui: &mut Ui, machine: &MachineInfo, agent: &AgentInfo) {
    policy_waiting(app, ui, machine, Some(&agent.name));
    if app.model.outbox.is_leaving(machine.id, &agent.name) {
        kit::badge(ui, icons::CLOCK, "Removal waiting", Tone::Warn);
    }
    if app.model.is_lead(&names::address(machine, agent)) {
        super::fleet::lead_badge(ui);
    }
}

/// From the right end. On a narrow window the badges are above them, and the
/// menu takes the room that is left.
fn agent_buttons(
    app: &mut App,
    ui: &mut Ui,
    machine: &MachineInfo,
    agent: &AgentInfo,
    narrow: bool,
) {
    let address = names::address(machine, agent);
    let blocked = app.model.blocked();
    let leaving = app.model.outbox.is_leaving(machine.id, &agent.name);
    let name = format!("Remove {address} from the room");
    let refused = blocked.or(leaving.then_some("murmur removes it when its machine is back"));
    if icon_button_if(ui, icons::TRASH, &name, refused).clicked() {
        app.overlay = Some(Overlay::Confirm(dismiss(machine, &agent.name)));
    }
    super::fleet::restart(app, ui, machine, &address);
    super::overview::pencil(app, ui, machine, agent);
    let can_lead = !leaving && !app.model.is_lead(&address) && app.model.guest().is_none();
    let space = match (narrow, can_lead) {
        (false, _) => POLICY,
        (true, false) => ui.available_width(),
        (true, true) => ui.available_width() - theme::control(ui) - theme::GAP,
    };
    own_policy(app, ui, machine, agent, space);
    if !narrow {
        agent_badges(app, ui, machine, agent);
    }
    if can_lead {
        let name = format!("Make {address} the lead");
        if icon_button_if(ui, icons::CROWN, &name, blocked).clicked() {
            let agent = address.clone();
            app.act(Action::Lead(address), Request::SetLead { agent });
        }
    }
}

/// The agents of another Human, to look at only.
fn theirs(app: &App, ui: &mut Ui, machine: &MachineInfo) {
    for agent in &machine.agents {
        let address = names::address(machine, agent);
        kit::controls(ui, |ui| {
            kit::text(ui, model::title(agent), theme::medium(theme::BODY), None);
            if app.model.is_lead(&address) {
                super::fleet::lead_badge(ui);
            }
            let small = theme::medium(theme::SMALL);
            kit::text(ui, address.to_string(), small, Some(Tone::Plain));
        });
    }
}

/// The first choice, which returns to what is inherited.
fn inherited(agent: Option<&Name>) -> (&'static str, &'static str) {
    match agent {
        Some(_) => ("Inherit", "Uses the policy of its machine."),
        None => ("Default", "Uses Ask, the built-in policy."),
    }
}

/// A change that an unreachable machine does not know yet.
fn policy_waiting(app: &App, ui: &mut Ui, machine: &MachineInfo, agent: Option<&Name>) {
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
pub fn own_policy(
    app: &mut App,
    ui: &mut Ui,
    machine: &MachineInfo,
    agent: &AgentInfo,
    width: f32,
) {
    let policy = look::policy(agent.policy.policy).word;
    let own = agent.policy.source == PolicySource::Agent;
    let current = Some(own.then_some(agent.policy.policy));
    let word = match own {
        true => policy.into_owned(),
        false => format!("Inherited ({policy})"),
    };
    policy_menu(app, ui, machine, Some(&agent.name), current, &word, width);
}

/// Chooses a policy. The first entry returns to what is inherited.
fn policy_menu(
    app: &mut App,
    ui: &mut Ui,
    machine: &MachineInfo,
    agent: Option<&Name>,
    current: Option<Option<Policy>>,
    word: &str,
    width: f32,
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
        width,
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

fn dismiss(machine: &MachineInfo, agent: &Name) -> Confirm {
    let address = murmur_core::Address {
        agent: agent.clone(),
        machine: machine.name.clone(),
    };
    Confirm::act(
        format!("Remove {address} from the room?"),
        "It stops receiving messages and has no role or project here any more. The Claude session keeps running and \
         can join again. Its messages stay in the history."
            .into(),
        "Remove agent",
        Action::Change(Change::Dismiss {
            machine: machine.id,
            agent: agent.clone(),
        }),
        Request::DismissAgent { agent: address },
    )
}

fn remove_machine(machine: &MachineInfo) -> Confirm {
    Confirm::act(
        format!("Remove {} from the room?", machine.name),
        "This cannot be undone. The machine must join again with the password. It keeps what it \
         already received, but gets nothing new."
            .into(),
        "Remove machine",
        Action::RemoveMachine(machine.name.clone()),
        Request::RemoveMachine {
            machine: machine.name.clone(),
        },
    )
}
