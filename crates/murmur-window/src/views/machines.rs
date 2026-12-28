//! One machine in the settings: its name, its agents and their policies.

use eframe::egui::{Align, ComboBox, Layout, Role, Ui, WidgetInfo};
use murmur_core::{Label as Name, Policy, PolicySource};
use murmur_proto::{AgentInfo, MachineInfo, Request, Scope};

use crate::{
    action::Action,
    app::App,
    icons,
    kit::{self, Button, icon_button_if},
    look,
    model::{self, MachinePolicy, machine_policy},
    names,
    outbox::Change,
    overlays::{Overlay, confirm::Confirm, rename::Rename},
    people,
    theme::{self, Tone},
};

const NARROW: f32 = 560.0;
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
    // The owner of a session can send any machine away.
    if machine.is_foreign && app.model.guest().is_some() {
        return;
    }
    let remove = Button::new("Remove").icon(icons::TRASH);
    let own = "Remove this machine from another one, or leave the session in a terminal";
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
    kit::controls(ui, |ui| {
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
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                kit::heading(ui, machine.name.as_str());
                people::badge(ui, machine);
                let place = match (machine.is_this, machine.online) {
                    (true, _) => "This machine",
                    (_, true) => "Online",
                    _ if machine.is_foreign => "Offline",
                    (_, false) => "Offline. Changes apply when it is back",
                };
                kit::faint(ui, place);
                super::fleet::version(ui, machine);
            });
        });
    });
    if narrow {
        ui.horizontal_wrapped(|ui| machine_buttons(app, ui, machine, true));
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
                MachinePolicy::Inherited => (Some(None), "Default (Ask)"),
                MachinePolicy::Unknown => (None, "Choose"),
            };
            policy_menu(app, ui, machine, None, current, word, POLICY);
            policy_waiting(app, ui, machine, None);
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                kit::text(ui, "Receive policy", theme::medium(theme::BODY), None);
                kit::faint(ui, model::policy_reach(machine));
            });
        });
    });
    for agent in &machine.agents {
        kit::divider(ui);
        ui.push_id(&agent.name, |ui| {
            agent_line(app, ui, machine, agent, narrow)
        });
    }
}

fn agent_line(app: &mut App, ui: &mut Ui, machine: &MachineInfo, agent: &AgentInfo, narrow: bool) {
    let address = names::address(machine, agent);
    let who = |ui: &mut Ui| {
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            kit::text(ui, model::title(agent), theme::medium(theme::BODY), None);
            kit::faint(ui, address.to_string());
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
    if app.model.is_orchestrator(&names::address(machine, agent)) {
        super::fleet::orchestrator_badge(ui);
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
    let name = format!("Remove {address} from the session");
    let refused = blocked.or(leaving.then_some("It is removed when its machine is back"));
    if icon_button_if(ui, icons::TRASH, &name, refused).clicked() {
        app.overlay = Some(Overlay::Confirm(dismiss(machine, &agent.name)));
    }
    super::fleet::restart(app, ui, machine, &address);
    let can_lead = !leaving && !app.model.is_orchestrator(&address) && app.model.guest().is_none();
    let room = match (narrow, can_lead) {
        (false, _) => POLICY,
        (true, false) => ui.available_width(),
        (true, true) => ui.available_width() - theme::control(ui) - theme::GAP,
    };
    let policy = look::policy(agent.policy.policy).word;
    let own = agent.policy.source == PolicySource::Agent;
    let current = Some(own.then_some(agent.policy.policy));
    let word = if own {
        policy.to_owned()
    } else {
        format!("Inherited ({policy})")
    };
    policy_menu(app, ui, machine, Some(&agent.name), current, &word, room);
    if !narrow {
        agent_badges(app, ui, machine, agent);
    }
    if can_lead {
        let name = format!("Make {address} the orchestrator");
        if icon_button_if(ui, icons::CROWN, &name, blocked).clicked() {
            let agent = address.clone();
            app.act(
                Action::Orchestrator(address),
                Request::SetOrchestrator { agent },
            );
        }
    }
}

/// The agents of another Human, to look at only.
fn theirs(app: &App, ui: &mut Ui, machine: &MachineInfo) {
    for agent in &machine.agents {
        let address = names::address(machine, agent);
        kit::controls(ui, |ui| {
            kit::text(ui, model::title(agent), theme::medium(theme::BODY), None);
            if app.model.is_orchestrator(&address) {
                super::fleet::orchestrator_badge(ui);
            }
            kit::faint(ui, address.to_string());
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
    let word = waiting.map_or(inherited(agent).0, |policy| look::policy(policy).word);
    kit::badge(ui, icons::CLOCK, &format!("{word} waiting"), Tone::Warn).on_hover_text(format!(
        "It takes effect when {} is reachable again",
        machine.name
    ));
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
    let mut chosen = None;
    let inherit = inherited(agent);
    let blocked = app.model.blocked();
    ui.add_enabled_ui(blocked.is_none(), |ui| {
        ui.spacing_mut().interact_size.y = theme::control(ui);
        let menu = ComboBox::from_id_salt("policy")
            .width(width)
            .height(f32::INFINITY)
            .truncate()
            .selected_text(word);
        let shown = menu.show_ui(ui, |ui| {
            kit::menu(ui);
            let policies = [Policy::Ask, Policy::Auto, Policy::Inbox, Policy::Block];
            let options = std::iter::once((None, inherit.0, inherit.1))
                .chain(policies.map(|p| (Some(p), look::policy(p).word, look::explain_policy(p))));
            for (policy, name, about) in options {
                if kit::choice(ui, current == Some(policy), true, name, about) {
                    chosen = Some(policy);
                }
            }
        });
        // All menus look alike, so a screen reader needs to hear whose it is.
        let whose = agent.map_or(machine.name.to_string(), |agent| {
            format!("{agent}@{}", machine.name)
        });
        let name = format!("Receive policy for {whose}: {word}");
        shown
            .response
            .widget_info(|| WidgetInfo::labeled(Role::ComboBox, blocked.is_none(), &name));
        kit::focus_ring(ui, &shown.response, theme::RADIUS);
        if let Some(reason) = blocked {
            shown.response.on_disabled_hover_text(reason);
        }
    });
    let Some(policy) = chosen.filter(|policy| current != Some(*policy)) else {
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
        format!("Remove {address} from the session?"),
        "It stops receiving messages and leaves its teams. The Claude session keeps running and \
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
        format!("Remove {} from the session?", machine.name),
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
