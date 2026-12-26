//! One machine in the settings: its name, its agents and their policies.

use eframe::egui::{
    Align, Button as MenuItem, ComboBox, Label, Layout, RichText, Role, Ui, WidgetInfo,
};
use murmur_core::{Label as Name, Policy, PolicySource};
use murmur_proto::{MachineInfo, Request, Scope};

use crate::{
    action::Action,
    app::App,
    icons,
    kit::{self, Button, icon_button},
    look,
    model::{self, MachinePolicy, machine_policy},
    names,
    outbox::Change,
    overlays::{Overlay, confirm::Confirm, rename::Rename},
    people,
    theme::{self, Tone},
};

const NARROW: f32 = 560.0;

fn machine_buttons(app: &mut App, ui: &mut Ui, machine: &MachineInfo) {
    let blocked = app.model.blocked();
    let is_guest = app.model.guest().is_some();
    if machine.is_foreign && is_guest {
        return;
    }
    let remove = Button::new("Remove").icon(icons::TRASH).small();
    let own = "Remove this machine from another one, or leave the session in a terminal";
    let refused = if machine.is_this { Some(own) } else { blocked };
    if ui.add(remove.blocked(refused)).clicked() {
        app.overlay = Some(Overlay::Confirm(remove_machine(machine)));
    }
    if machine.is_foreign {
        return;
    }
    let rename = Button::new("Rename").icon(icons::PENCIL_SIMPLE).small();
    if ui.add(rename.blocked(blocked)).clicked() {
        app.overlay = Some(Overlay::Rename(Rename::new(machine)));
    }
    super::fleet::update_button(app, ui, machine);
}

pub fn card(app: &mut App, ui: &mut Ui, machine: &MachineInfo) {
    let blocked = app.model.blocked();
    // On a small window the buttons would leave no room for the name.
    let narrow = ui.available_width() < NARROW;
    kit::line(ui, theme::CONTROL, |ui| {
        let glyph = if machine.is_this {
            icons::DESKTOP
        } else {
            icons::LAPTOP
        };
        kit::icon(ui, glyph, 20.0, Tone::Plain);
        kit::right(ui, |ui| {
            if !narrow {
                machine_buttons(app, ui, machine);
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
        kit::line(ui, theme::CONTROL, |ui| {
            kit::right(ui, |ui| machine_buttons(app, ui, machine));
        });
    }
    kit::divider(ui);
    if let Some(name) = people::other(machine) {
        kit::note(
            ui,
            format!("Only {name} decides about policies, restarts and updates here."),
        );
        return theirs(app, ui, machine);
    }
    kit::line(ui, theme::CONTROL, |ui| {
        kit::right(ui, |ui| {
            let (current, word) = match machine_policy(machine) {
                MachinePolicy::Set(policy) => (Some(Some(policy)), look::policy(policy).word),
                MachinePolicy::Inherited => (Some(None), "Default (Ask)"),
                MachinePolicy::Unknown => (None, "Choose"),
            };
            policy_menu(app, ui, machine, None, current, word);
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                kit::text(ui, "Receive policy", theme::medium(theme::BODY), None);
                kit::faint(ui, "for agents without their own");
            });
        });
    });
    for agent in &machine.agents {
        kit::divider(ui);
        ui.push_id(&agent.name, |ui| {
            ui.horizontal(|ui| {
                ui.set_height(40.0);
                kit::right(ui, |ui| {
                    let address = names::address(machine, agent);
                    let leaving = app.model.outbox.is_leaving(machine.id, &agent.name);
                    ui.add_enabled_ui(blocked.is_none() && !leaving, |ui| {
                        let name = format!("Remove {address} from the session");
                        if icon_button(ui, icons::X, &name).clicked() {
                            app.overlay = Some(Overlay::Confirm(dismiss(machine, &agent.name)));
                        }
                    });
                    super::fleet::restart(app, ui, machine, &address);
                    let policy = look::policy(agent.policy.policy).word;
                    let own = agent.policy.source == PolicySource::Agent;
                    let current = Some(own.then_some(agent.policy.policy));
                    let word = if own {
                        policy.to_owned()
                    } else {
                        format!("Inherited ({policy})")
                    };
                    policy_menu(app, ui, machine, Some(&agent.name), current, &word);
                    if leaving {
                        kit::badge(ui, icons::CLOCK, "Removal waiting", Tone::Warn);
                    }
                    if app.model.is_orchestrator(&address) {
                        kit::badge(ui, icons::CROWN, "Orchestrator", Tone::Accent)
                            .on_hover_text(look::ORCHESTRATOR);
                    } else if !leaving && app.model.guest().is_none() {
                        ui.add_enabled_ui(blocked.is_none(), |ui| {
                            let name = format!("Make {address} the orchestrator");
                            if icon_button(ui, icons::CROWN, &name).clicked() {
                                let agent = address.clone();
                                app.act(
                                    Action::Orchestrator(address.clone()),
                                    Request::SetOrchestrator { agent },
                                );
                            }
                        });
                    }
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        kit::text(ui, model::title(agent), theme::medium(theme::BODY), None);
                        kit::faint(ui, address.to_string());
                    });
                });
            });
        });
    }
}

/// The agents of another Human, to look at only.
fn theirs(app: &App, ui: &mut Ui, machine: &MachineInfo) {
    for agent in &machine.agents {
        let address = names::address(machine, agent);
        kit::line(ui, theme::CONTROL, |ui| {
            kit::text(ui, model::title(agent), theme::medium(theme::BODY), None);
            if app.model.is_orchestrator(&address) {
                kit::badge(ui, icons::CROWN, "Orchestrator", Tone::Accent)
                    .on_hover_text(look::ORCHESTRATOR);
            }
            kit::faint(ui, address.to_string());
        });
    }
}

/// Chooses a policy. The first entry returns to what is inherited.
fn policy_menu(
    app: &mut App,
    ui: &mut Ui,
    machine: &MachineInfo,
    agent: Option<&Name>,
    current: Option<Option<Policy>>,
    word: &str,
) {
    let mut chosen = None;
    let inherit = match agent {
        Some(_) => ("Inherit", "Uses the policy of its machine."),
        None => ("Default", "Uses Ask, the built-in policy."),
    };
    let blocked = app.model.blocked().is_some();
    ui.add_enabled_ui(!blocked, |ui| {
        ui.spacing_mut().interact_size.y = theme::CONTROL;
        let menu = ComboBox::from_id_salt("policy")
            .width(150.0)
            .selected_text(word);
        let shown = menu.show_ui(ui, |ui| {
            ui.set_min_width(340.0);
            let policies = [Policy::Ask, Policy::Auto, Policy::Inbox, Policy::Block];
            let options = std::iter::once((None, inherit.0, inherit.1))
                .chain(policies.map(|p| (Some(p), look::policy(p).word, look::explain_policy(p))));
            for (policy, name, about) in options {
                let selected = current == Some(policy);
                let mark = if selected { icons::CHECK } else { "   " };
                let label = format!("{mark}  {name}");
                let item = MenuItem::selectable(selected, label).min_size([330.0, 26.0].into());
                let item = ui.add(item);
                kit::focus_ring(ui, &item, theme::RADIUS);
                if item.clicked() {
                    chosen = Some(policy);
                }
                ui.add(Label::new(RichText::new(about).small().weak()).wrap());
            }
        });
        // All menus look alike, so a screen reader needs to hear whose it is.
        let whose = agent.map_or(machine.name.to_string(), |agent| {
            format!("{agent}@{}", machine.name)
        });
        let name = format!("Receive policy for {whose}: {word}");
        shown
            .response
            .widget_info(|| WidgetInfo::labeled(Role::ComboBox, !blocked, &name));
        kit::focus_ring(ui, &shown.response, theme::RADIUS);
    });
    if let Some(waiting) = app.model.outbox.policy(machine.id, agent) {
        let word = waiting.map_or(inherit.0, |policy| look::policy(policy).word);
        kit::badge(ui, icons::CLOCK, &format!("{word} waiting"), Tone::Warn).on_hover_text(
            format!("It takes effect when {} is reachable again", machine.name),
        );
    }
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
