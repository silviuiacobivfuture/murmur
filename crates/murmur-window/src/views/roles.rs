//! The main machine, who stands in for it, and where new leads start, as part of
//! the settings.

use eframe::egui::{Align, Layout, Ui};
use murmur_core::Label;
use murmur_proto::{Holder, Holding, MachineInfo, Request, Role, RoleFacts, RoleRequest, Status};

use super::begin;
use crate::{
    action::Action,
    app::App,
    icons,
    kit::{self, Button, Select, icon_button_if},
    overlays::Overlay,
    theme::{self, Tone},
};

/// How wide the menu for a machine is.
const MOVE: f32 = 150.0;
/// Below this width the menu goes under the name.
const NARROW: f32 = 480.0;

pub fn role_name(role: Role, room: &str) -> String {
    match role {
        Role::Main => "the main machine".into(),
        Role::Lead => format!("the place for new leads of the room {room}"),
    }
}

/// What a machine said about roles, if that still holds.
pub fn facts(machine: &MachineInfo) -> Option<&RoleFacts> {
    let facts = machine.facts.as_ref().filter(|_| machine.online)?;
    facts.roles.as_ref()
}

/// The machines of this Human.
pub fn own(status: &Status) -> impl Iterator<Item = &MachineInfo> {
    status.machines.iter().filter(|machine| !machine.is_foreign)
}

/// Why a machine cannot have a role now, or `None`.
fn cannot_take(machine: &MachineInfo, role: Role) -> Option<String> {
    let name = &machine.name;
    if !machine.online {
        return Some(format!("{name} is offline"));
    }
    match facts(machine) {
        None => Some(format!("{name} needs a newer murmur")),
        Some(facts) if role == Role::Main && !facts.able => {
            Some(format!("{name} cannot serve the page"))
        }
        Some(_) => None,
    }
}

/// How the holder is doing, if that is worth telling: a word and what follows.
fn state(holder: &Holder) -> Option<(String, String)> {
    let machine = &holder.machine;
    let other = holder.standing_in.as_ref();
    let other = other.map_or("another machine", |name| name.as_str());
    Some(match holder.state {
        Holding::Unknown | Holding::Here => return None,
        Holding::Missing => (
            format!("{machine} cannot be reached"),
            format!("If {machine} is away for 2 minutes, another machine takes over by itself."),
        ),
        Holding::Replaced => (
            format!("{other} stands in"),
            format!(
                "{machine} is away, so {other} does its work. Once {machine} is back for good, \
                 it asks you for it. If it never comes back, move this to {other}."
            ),
        ),
        Holding::Returning => (
            format!("{machine} is back"),
            format!("{machine} was away. In a few minutes it asks you whether it gets this back."),
        ),
        Holding::Moving => (
            "Moving".into(),
            "You accepted that it moves. This takes up to a minute.".into(),
        ),
    })
}

/// One quiet line above every view while another machine does the work.
pub fn stand_in(ui: &mut Ui, status: &Status) {
    let main = status.roles.main.as_ref();
    let Some(main) = main.filter(|main| main.state == Holding::Replaced) else {
        return;
    };
    if let (Some(_), Some((word, about))) = (&main.standing_in, state(main)) {
        let word = format!("{word} for {}", main.machine);
        kit::badge(ui, icons::DESKTOP, &word, Tone::Warn).on_hover_text(about);
    }
}

/// Which machine serves the page, and who stands in for it.
pub fn main(app: &mut App, ui: &mut Ui, status: &Status) {
    let about = "It serves the page for all of your rooms, to phones and browsers. Best is \
                 the one that is on the most.";
    role(app, ui, status, Role::Main, about);
    order(app, ui, status);
}

/// Said while the following is not shown.
pub fn leads_in_short(status: &Status) -> String {
    let on = status.roles.lead_on.as_ref();
    on.map_or("Not known yet".into(), |on| {
        format!("Start on {}", on.machine)
    })
}

/// Where new leads start, and whether that is allowed here.
pub fn settings(app: &mut App, ui: &mut Ui, status: &Status) {
    kit::card(ui, |ui| {
        let about = "Unless you choose another machine when you start one. It need not be the \
                     main machine.";
        role(app, ui, status, Role::Lead, about);
    });
    kit::card(ui, |ui| begin::settings(app, ui, status));
}

fn role(app: &mut App, ui: &mut Ui, status: &Status, role: Role, about: &str) {
    let (name, holder) = match role {
        Role::Main => ("Main machine", &status.roles.main),
        Role::Lead => ("New leads start on", &status.roles.lead_on),
    };
    let holder = holder.as_ref();
    let request = status.role_requests.iter().find(|other| other.role == role);
    let is_other = |machine: &&MachineInfo| holder.is_none_or(|h| h.machine != machine.name);
    let others: Vec<_> = own(status).filter(is_other).collect();
    let why_not: Vec<_> = others
        .iter()
        .filter_map(|machine| cannot_take(machine, role))
        .collect();
    let fit: Vec<_> = others
        .iter()
        .filter(|machine| cannot_take(machine, role).is_none())
        .map(|machine| &machine.name)
        .collect();
    let closed = app.model.guest().filter(|_| role == Role::Lead);
    let offered = if closed.is_none() { &fit[..] } else { &[] };
    let narrow = ui.available_width() < NARROW;
    kit::controls(ui, |ui| {
        kit::right(ui, |ui| {
            if !narrow {
                change(app, ui, status, (role, name), request, offered);
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                kit::text(ui, name, theme::medium(theme::BODY), None);
                match holder {
                    Some(holder) => {
                        let name = holder.machine.as_str();
                        kit::text(ui, name, theme::bold(theme::BODY), None);
                    }
                    None => {
                        kit::faint(ui, "Not known yet");
                    }
                }
                if !narrow {
                    condition(ui, holder);
                }
            });
        });
    });
    if narrow {
        condition(ui, holder);
    }
    if narrow && (request.is_some() || !offered.is_empty()) {
        change(app, ui, status, (role, name), request, offered);
    }
    let mut lines = vec![about.to_owned()];
    lines.extend(holder.and_then(state).map(|(_, about)| about));
    match closed {
        Some(closed) => lines.push(format!("{closed}.")),
        None if !fit.is_empty() => {}
        None if why_not.is_empty() => {
            lines.push("You have no other machine in this room.".into());
        }
        None => lines.push(format!("It cannot move now: {}.", why_not.join(", "))),
    }
    kit::note(ui, lines.join(" "));
}

/// How the holder is doing, or that nobody chose it.
fn condition(ui: &mut Ui, holder: Option<&Holder>) {
    let Some(holder) = holder else {
        return;
    };
    match state(holder) {
        Some((word, _)) => {
            match holder.state {
                Holding::Moving => kit::takeover_badge(ui, icons::DESKTOP, &word),
                Holding::Returning => kit::badge(ui, icons::DESKTOP, &word, Tone::Plain),
                _ => kit::badge(ui, icons::DESKTOP, &word, Tone::Warn),
            };
        }
        None if !holder.is_chosen => {
            kit::faint(ui, "chosen by murmur");
        }
        None => {}
    }
}

/// Offers what can be done about a role now: to answer a request, or to ask.
fn change(
    app: &mut App,
    ui: &mut Ui,
    status: &Status,
    (role, name): (Role, &str),
    request: Option<&RoleRequest>,
    fit: &[&Label],
) {
    if let Some(request) = request {
        let color = crate::theme::Palette::of(ui).takeover;
        let answer = Button::new("Answer the request")
            .icon(icons::ARROWS_LEFT_RIGHT)
            .primary_in(color);
        if ui.add(answer).clicked() {
            app.overlay = Some(Overlay::Takeover(request.id));
        }
        return;
    }
    if fit.is_empty() {
        return;
    }
    let about = "Asks you to accept it first. Nothing moves before that.";
    let options: Vec<_> = fit
        .iter()
        .map(|name| (name.to_string(), about.to_owned()))
        .collect();
    let menu = Select {
        id: name,
        name: match role {
            Role::Main => "Move the main machine to another one",
            Role::Lead => "Start new leads on another machine",
        },
        word: "Move to",
        width: MOVE,
        blocked: app.model.blocked(),
    };
    if let Some(to) = menu
        .show(ui, &options, None)
        .and_then(|index| fit.get(index))
    {
        let to = Label::clone(to);
        let room = status.room.as_ref().map_or("", |name| name.as_str());
        let action = Action::Role {
            to: to.clone(),
            role: role_name(role, room),
        };
        app.act(action, Request::AskRole { role, to });
    }
}

fn order(app: &mut App, ui: &mut Ui, status: &Status) {
    let main = status.roles.main.as_ref().map(|main| &main.machine);
    let order = status.roles.order.iter();
    let names: Vec<_> = order.filter(|name| Some(*name) != main).cloned().collect();
    if names.is_empty() {
        return;
    }
    kit::divider(ui);
    let title = format!("If {} is away", main.map_or("it", |main| main.as_str()));
    kit::text(ui, title, theme::medium(theme::BODY), None);
    kit::note(
        ui,
        "After 2 minutes, the first of these that is on takes over by itself, and murmur tells \
         you.",
    );
    let busy = app.is_pending(|action| *action == Action::MainOrder);
    let blocked = app.model.blocked().or(busy.then_some("Already changing"));
    let mut swap = None;
    for (index, name) in names.iter().enumerate() {
        let is_last = index + 1 == names.len();
        kit::controls(ui, |ui| {
            kit::right(ui, |ui| {
                let end = blocked.or(is_last.then_some("It is the last already"));
                let down = format!("Move {name} down");
                if icon_button_if(ui, icons::ARROW_DOWN, &down, end).clicked() {
                    swap = Some(index);
                }
                let end = blocked.or((index == 0).then_some("It is the first already"));
                let up = format!("Move {name} up");
                if icon_button_if(ui, icons::ARROW_UP, &up, end).clicked() {
                    swap = Some(index - 1);
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    kit::faint(ui, format!("{}.", index + 1));
                    kit::text(ui, name.as_str(), theme::regular(theme::BODY), None);
                });
            });
        });
    }
    if let Some(first) = swap {
        let mut order = names;
        order.swap(first, first + 1);
        app.act(Action::MainOrder, Request::SetMainOrder { order });
    }
}
