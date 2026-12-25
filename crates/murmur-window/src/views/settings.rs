//! Appearance, machines and agents, the web page and phones.

use eframe::egui::{
    Align, Button as MenuItem, ComboBox, Label, Layout, RichText, Role, Ui, WidgetInfo,
};
use murmur_core::{Label as Name, Policy, PolicySource};
use murmur_proto::{MachineInfo, Request, Scope};

use crate::{
    action::{Action, PinChange, show_path},
    app::App,
    icons,
    kit::{self, Button, icon_button, segmented},
    look,
    model::{self, MachinePolicy, machine_policy},
    names,
    outbox::Change,
    overlays::{Overlay, confirm::Confirm, files::FilePicker, pin::PinPrompt, rename::Rename},
    prefs::Look,
    text,
    theme::{self, Tone},
};

const NARROW: f32 = 560.0;

pub fn show(app: &mut App, ui: &mut Ui) {
    let Some(status) = app.model.status.clone() else {
        return;
    };
    super::header(ui, "Settings", "", |_| {});
    kit::column(ui, "settings", 820.0, |ui| {
        section(
            ui,
            "Machines and agents",
            "Changes work from any machine in the session.",
        );
        super::fleet::update_all(app, ui, &status);
        for machine in &status.machines {
            ui.push_id(machine.id.0, |ui| {
                kit::card(ui, |ui| machine_card(app, ui, machine));
            });
        }
        section(
            ui,
            "Trusted nets",
            "The networks this session may live on. It belongs to one at a time.",
        );
        kit::card(ui, |ui| super::nets::show(app, ui, &status));
        section(
            ui,
            "Web page",
            "Check on your agents from a phone in the same tailnet.",
        );
        kit::card(ui, |ui| super::mobile::show(app, ui, &status));
        section(
            ui,
            "PIN",
            "Stops agents with shell access from acting as you.",
        );
        kit::card(ui, |ui| control_pin(app, ui, status.pin_set));
        section(
            ui,
            "Notifications",
            "How this machine tells you that an agent needs you.",
        );
        kit::card(ui, |ui| super::popups::show(app, ui, status.popups));
        section(ui, "Storage", "How much this machine keeps.");
        kit::card(ui, |ui| super::storage::show(app, ui));
        section(ui, "Experimental", "May change or go away.");
        kit::card(ui, |ui| super::sending::show(app, ui, status.fast_sending));
        section(ui, "This window", "");
        kit::card(ui, |ui| window(app, ui));
        ui.add_space(8.0);
        kit::faint(
            ui,
            format!("murmur {}", text::one_line(&status.version, 40)),
        );
    });
}

fn section(ui: &mut Ui, title: &str, about: &str) {
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        kit::heading(ui, title);
        kit::faint(ui, about);
    });
}

fn machine_buttons(app: &mut App, ui: &mut Ui, machine: &MachineInfo) {
    let blocked = app.model.blocked();
    let remove = Button::new("Remove").icon(icons::TRASH).small();
    let own = "Remove this machine from another one, or leave the session in a terminal";
    let refused = if machine.is_this { Some(own) } else { blocked };
    if ui.add(remove.blocked(refused)).clicked() {
        app.overlay = Some(Overlay::Confirm(remove_machine(machine)));
    }
    let rename = Button::new("Rename").icon(icons::PENCIL_SIMPLE).small();
    if ui.add(rename.blocked(blocked)).clicked() {
        app.overlay = Some(Overlay::Rename(Rename::new(machine)));
    }
    super::fleet::update_button(app, ui, machine);
}

fn machine_card(app: &mut App, ui: &mut Ui, machine: &MachineInfo) {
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
                let place = match (machine.is_this, machine.online) {
                    (true, _) => "This machine",
                    (_, true) => "Online",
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
                    } else if !leaving {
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

fn control_pin(app: &mut App, ui: &mut Ui, set: bool) {
    let blocked = app.model.blocked();
    let mut change = None;
    kit::line(ui, theme::CONTROL, |ui| {
        kit::right(ui, |ui| {
            if set {
                let remove = Button::new("Remove").icon(icons::TRASH).blocked(blocked);
                if ui.add(remove).clicked() {
                    change = Some(PinChange::Remove);
                }
                if ui.add(Button::new("Change").blocked(blocked)).clicked() {
                    change = Some(PinChange::Change);
                }
            } else if ui
                .add(Button::new("Set a PIN").icon(icons::LOCK).blocked(blocked))
                .clicked()
            {
                change = Some(PinChange::Set);
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let (glyph, word, tone) = match (set, app.model.is_locked()) {
                    (false, _) => (icons::LOCK_OPEN, "Not set", Tone::Plain),
                    (true, true) => (icons::LOCK, "Set, locked", Tone::Good),
                    (true, false) => (icons::LOCK_OPEN, "Set, unlocked", Tone::Accent),
                };
                kit::badge(ui, glyph, word, tone);
            });
        });
    });
    if !set {
        kit::note(
            ui,
            "Recommended only if your agents run commands without asking you: they could then \
             use murmur to allow their own messages or write as you.",
        );
    }
    kit::note(
        ui,
        "With a PIN, sending as you, allowing messages and changing settings ask for it once. \
         The window locks again after 10 minutes without input, or with Ctrl+L. Notifications \
         can then no longer allow a message.",
    );
    if let Some(change) = change {
        app.overlay = Some(Overlay::Pin(PinPrompt::edit(change)));
    }
}

fn window(app: &mut App, ui: &mut Ui) {
    kit::line(ui, theme::CONTROL, |ui| {
        kit::text(ui, "Theme", theme::medium(theme::BODY), None);
        let options = [
            (Look::Dark, icons::MOON, "Dark"),
            (Look::Light, icons::SUN, "Light"),
            (Look::System, icons::CIRCLE_HALF, "System"),
        ];
        if let Some(look) = segmented(ui, &options, Some(app.prefs.theme)) {
            app.prefs.theme = look;
            ui.ctx().set_theme(look);
            app.save_prefs();
        }
    });
    kit::divider(ui);
    kit::line(ui, theme::CONTROL, |ui| {
        kit::right(ui, |ui| {
            if ui.add(Button::new("Change").icon(icons::FOLDER)).clicked() {
                app.overlay = Some(Overlay::Files(FilePicker::folder(
                    app.save_folder(),
                    ui.ctx(),
                )));
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                kit::text(ui, "Save files to", theme::medium(theme::BODY), None);
                kit::text(
                    ui,
                    show_path(&app.save_folder()),
                    theme::regular(theme::BODY),
                    Some(Tone::Plain),
                );
            });
        });
    });
}
