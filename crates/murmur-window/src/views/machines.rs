//! The machines of the room: whether each is there, its version, what other agents
//! may do on it, and which of its agents run. What belongs to one agent is on the
//! page of that agent.

use eframe::egui::{Align, Context, Id, Layout, Rect, Role, Sense, Ui, WidgetInfo, vec2};
use murmur_core::Label as Name;
use murmur_proto::{AgentInfo, MachineInfo, Request};

use super::{fleet, home, overview::ALONE, policies, updates};
use crate::{
    action::Action,
    app::App,
    icons,
    kit::{self, Button, Row, icon_button_if},
    look, model, names,
    outbox::Change,
    overlays::{Overlay, confirm::Confirm, rename::Rename},
    people, text,
    theme::{self, Tone},
};

/// Below this the buttons would leave no room for the name.
pub const NARROW: f32 = 560.0;

pub fn show(app: &mut App, ui: &mut Ui) {
    let Some(status) = app.model.status.clone() else {
        return;
    };
    let about = in_short(app);
    super::header(app, ui, "Machines", &about, |_, _| {});
    kit::column(ui, "machines", theme::WIDEST, |ui| {
        ui.spacing_mut().item_spacing.y = 8.0;
        for machine in &status.machines {
            let guess = 90.0 + 56.0 * (1 + machine.agents.len()) as f32;
            kit::lazily(ui, ("machine", machine.id), guess, |ui| {
                part(app, ui, machine);
            });
        }
        if status.machines.len() == 1 {
            kit::note(ui, ALONE);
            ui.add_space(home::AFTER);
        }
        kit::section(
            ui,
            "New versions",
            |_| {},
            |ui| {
                fleet::update_all(app, ui, &status);
                updates::settings(app, ui, &status);
            },
        );
    });
}

/// How many there are, and how many of them are not there.
pub fn in_short(app: &App) -> String {
    let machines = app.model.status.iter().flat_map(|status| &status.machines);
    let away = machines.clone().filter(|machine| !machine.online).count();
    let all = text::plural(machines.count() as u64, "machine", "machines");
    match away {
        0 => all,
        away => format!("{all}, {away} offline"),
    }
}

fn wanted() -> Id {
    Id::unique("wanted machine")
}

/// Shows this machine among the others as soon as they are drawn.
pub fn go_to(ctx: &Context, name: &Name) {
    ctx.data_mut(|data| data.insert_temp(wanted(), name.to_string()));
}

/// One machine, which the keys can mark as a whole.
fn part(app: &mut App, ui: &mut Ui, machine: &MachineInfo) {
    let drawn = ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        card(app, ui, machine);
    });
    let rect = drawn.response.rect;
    let id = Id::unique(("machine", machine.id));
    let response = ui.interact(rect, id, Sense::focusable_noninteractive());
    let name = machine.name.as_str();
    response.widget_info(|| WidgetInfo::labeled(Role::Group, true, name));
    kit::marks::note(ui, id, rect, false);
    let around = rect.expand2(vec2(8.0, 4.0));
    kit::focus_ring(ui, &response.clone().with_new_rect(around), theme::ROUND);
    let is_wanted = ui.data(|data| data.get_temp::<String>(wanted()));
    if is_wanted.is_some_and(|wanted| wanted == name) {
        ui.data_mut(|data| data.remove::<String>(wanted()));
        response.request_focus();
        let height = ui.clip_rect().height();
        let top = Rect::from_min_size(rect.min, vec2(1.0, height));
        ui.scroll_to_rect(top, Some(Align::TOP));
    }
    ui.add_space(24.0);
}

/// From the right end, or from the left if they continue below.
fn buttons(app: &mut App, ui: &mut Ui, machine: &MachineInfo, from_left: bool) {
    let mut buttons = [remove_button, rename_button, fleet::update_button];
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
    let own = "Remove this machine from another one, or leave the room on its page";
    let refused = match machine.is_this {
        true => Some(own),
        false => app.model.blocked(),
    };
    let name = format!("Remove {}", machine.name);
    let remove = Button::new("Remove").named(&name).danger();
    if ui.add(remove.blocked(refused)).clicked() {
        app.overlay = Some(Overlay::Confirm(remove_machine(machine)));
    }
}

fn rename_button(app: &mut App, ui: &mut Ui, machine: &MachineInfo) {
    if machine.is_foreign {
        return;
    }
    let name = format!("Rename {}", machine.name);
    let rename = Button::new("Rename").named(&name);
    if ui.add(rename.blocked(app.model.blocked())).clicked() {
        app.overlay = Some(Overlay::Rename(Rename::new(machine)));
    }
}

fn card(app: &mut App, ui: &mut Ui, machine: &MachineInfo) {
    let narrow = ui.available_width() < NARROW;
    kit::controls(ui, |ui| {
        let glyph = kit::machine_icon(machine.is_this);
        kit::icon(ui, glyph, theme::ICON_CARD, Tone::Plain);
        kit::right(ui, |ui| {
            if !narrow {
                buttons(app, ui, machine, false);
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                kit::heading(ui, machine.name.as_str());
                people::badge(ui, machine);
                match (machine.is_this, machine.online) {
                    (true, _) => {
                        kit::faint(ui, "This machine");
                    }
                    (_, true) => {}
                    (_, false) => {
                        let place = match machine.is_foreign {
                            true => "Offline",
                            false => "Offline. Changes apply when it is back",
                        };
                        kit::badge(ui, icons::WIFI_SLASH, place, Tone::Plain);
                    }
                }
                if !narrow {
                    fleet::version(ui, machine);
                }
            });
        });
    });
    if narrow {
        fleet::version(ui, machine);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            buttons(app, ui, machine, true);
        });
    }
    if let Some(status) = app.model.status.as_ref().filter(|_| machine.is_this)
        && !status.rooms.is_empty()
    {
        kit::note(ui, super::room_people::in_rooms(status));
    }
    if let Some(name) = people::other(machine) {
        kit::note(
            ui,
            format!("Only {name} decides about policies, restarts and updates here."),
        );
        return theirs(app, ui, machine);
    }
    policies::of_machine(app, ui, machine);
    for agent in &machine.agents {
        agent_line(app, ui, machine, agent);
    }
}

/// The way to the page of an agent, and what is done to it as a program.
fn agent_line(app: &mut App, ui: &mut Ui, machine: &MachineInfo, agent: &AgentInfo) {
    let address = names::address(machine, agent);
    let title = model::title(agent);
    let state = look::agent(agent.status, machine.online);
    let is_leaving = app.model.outbox.is_leaving(machine.id, &agent.name);
    let named = Some(agent.name.to_string()).filter(|name| *name != title);
    let about: Vec<_> = named.into_iter().chain([state.word.to_string()]).collect();
    let mut opened = false;
    let height = 48.0;
    kit::line(ui, height, |ui| {
        kit::right(ui, |ui| {
            let name = format!("Remove {address} from the room");
            let leaving = is_leaving.then_some("murmur removes it when its machine is back");
            let refused = app.model.blocked().or(leaving);
            if icon_button_if(ui, icons::TRASH, &name, refused).clicked() {
                app.overlay = Some(Overlay::Confirm(dismiss(machine, &agent.name)));
            }
            fleet::restart(app, ui, machine, &address);
            ui.add_space(8.0);
            let row = Row {
                id: Id::unique(("agent of machine", &address)),
                height,
                selected: false,
                bleed: kit::PADDING,
                name: &format!("Open {title}, {address}, {}", state.word),
            };
            let pressed = kit::row(ui, &row, |ui| {
                kit::icon(ui, state.icon, theme::ICON_LIST, state.tone);
                kit::right(ui, |ui| {
                    kit::leads(ui);
                    if is_leaving {
                        kit::badge(ui, icons::CLOCK, "Removal waiting", Tone::Warn);
                    }
                    if app.model.is_lead(&address) {
                        fleet::lead_badge(ui);
                    }
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 0.0;
                            kit::text(ui, title, theme::medium(theme::BODY), None);
                            let small = theme::regular(theme::SMALL);
                            kit::text(ui, about.join(" · "), small, Some(Tone::Plain));
                        });
                    });
                });
            });
            opened = pressed.clicked();
        });
    });
    if opened {
        app.open_about(address);
    }
}

/// The agents of another Human, to look at only.
fn theirs(app: &App, ui: &mut Ui, machine: &MachineInfo) {
    for agent in &machine.agents {
        let address = names::address(machine, agent);
        kit::controls(ui, |ui| {
            kit::text(ui, model::title(agent), theme::medium(theme::BODY), None);
            if app.model.is_lead(&address) {
                fleet::lead_badge(ui);
            }
            let small = theme::medium(theme::SMALL);
            kit::text(ui, address.to_string(), small, Some(Tone::Plain));
        });
    }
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
