//! The networks this session may live on, as part of the settings.

use eframe::egui::{Align, Layout, Ui};
use murmur_proto::{NetInfo, Nets, Status};

use crate::{
    app::App,
    icons,
    kit::{self, Button, icon_button_if},
    overlays::{
        Overlay,
        net::{Edit, NetEdit},
    },
    text,
    theme::{self, Tone},
};

pub fn show(app: &mut App, ui: &mut Ui, status: &Status) {
    let nets = match app.loaded.nets() {
        Some(Ok(nets)) => nets.clone(),
        Some(Err(failure)) => {
            kit::note(
                ui,
                format!("{}. To fix it, {}", failure.message, failure.fix),
            );
            if ui.add(Button::new("Try again")).clicked() {
                app.loaded.want_nets();
            }
            return;
        }
        None => {
            kit::note(ui, "Loading");
            return;
        }
    };
    if nets.session != status.net {
        app.loaded.want_nets();
    }
    let mut edit = None;
    let guest = app.model.guest();
    let blocked = app.model.blocked().or(guest.as_deref());
    if nets.trusted.is_empty() {
        kit::note(
            ui,
            "No net is trusted yet, so this session works on any network.",
        );
    }
    for net in &nets.trusted {
        ui.push_id(net.name.as_str(), |ui| {
            one(ui, &nets, net, status, blocked, &mut edit)
        });
        kit::divider(ui);
    }
    if let Some(active) = &nets.active
        && !nets.trusted.iter().any(|net| net.id == *active)
    {
        let tailnet = text::one_line(&active.tailnet, 60);
        kit::controls(ui, |ui| {
            kit::right(ui, |ui| {
                let add = Button::new("Trust this net").icon(icons::PLUS);
                if ui.add(add.blocked(blocked)).clicked() {
                    edit = Some(Edit::Add(tailnet.clone()));
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    kit::text(ui, tailnet.as_str(), theme::medium(theme::BODY), None);
                    kit::faint(ui, "This machine is on it now");
                });
            });
        });
    }
    let others = nets.found.iter();
    let others: Vec<_> = others
        .filter(|net| net.trusted.is_none() && !net.is_active)
        .map(|net| text::one_line(&net.tailnet, 60))
        .collect();
    if !others.is_empty() {
        let others = others.join(", ");
        kit::note(
            ui,
            format!("Also logged in here: {others}. Switch to one in Tailscale to trust it."),
        );
    }
    kit::note(
        ui,
        guest.as_deref().unwrap_or(
            "Every change asks for the session password. Machines on different nets cannot \
             reach each other.",
        ),
    );
    if let Some(edit) = edit {
        app.overlay = Some(Overlay::Net(NetEdit::new(edit)));
    }
}

#[derive(Clone, Copy)]
enum Part {
    Use,
    Move,
    Rename,
    Remove,
}

/// One of the buttons of a net, if it applies to it.
fn button(
    ui: &mut Ui,
    part: Part,
    net: &NetInfo,
    (is_session, is_active): (bool, bool),
    blocked: Option<&str>,
    edit: &mut Option<Edit>,
) {
    let name = &net.name;
    let (response, change) = match part {
        Part::Use if !is_active => {
            let label = format!("Switch this machine to {name}");
            let button = Button::new("Switch").named(&label).blocked(blocked);
            (ui.add(button), Edit::Use(name.clone()))
        }
        Part::Move if !is_session => {
            let label = format!("Move the session to {name}");
            let button = Button::new("Move session here").named(&label);
            (ui.add(button.blocked(blocked)), Edit::Move(name.clone()))
        }
        Part::Rename => {
            let label = format!("Rename the net {name}");
            let response = icon_button_if(ui, icons::PENCIL_SIMPLE, &label, blocked);
            (response, Edit::Rename(name.clone()))
        }
        Part::Remove if !is_session => {
            let label = format!("Stop trusting {name}");
            let response = icon_button_if(ui, icons::TRASH, &label, blocked);
            (response, Edit::Remove(name.clone()))
        }
        _ => return,
    };
    if response.clicked() {
        *edit = Some(change);
    }
}

fn one(
    ui: &mut Ui,
    nets: &Nets,
    net: &NetInfo,
    status: &Status,
    blocked: Option<&str>,
    edit: &mut Option<Edit>,
) {
    let name = &net.name;
    let is_active = nets.active.as_ref() == Some(&net.id);
    let is_session = nets.session.as_ref() == Some(name);
    let small = theme::is_small(ui);
    let title = |ui: &mut Ui| kit::text(ui, name.as_str(), theme::medium(theme::BODY), None);
    if small {
        title(ui);
    } else {
        kit::controls(ui, |ui| {
            kit::right(ui, |ui| {
                for part in [Part::Remove, Part::Rename, Part::Move, Part::Use] {
                    button(ui, part, net, (is_session, is_active), blocked, edit);
                }
                ui.with_layout(Layout::left_to_right(Align::Center), title);
            });
        });
    }
    ui.horizontal(|ui| {
        if is_session {
            kit::badge(ui, icons::CHECK_CIRCLE, "Session", Tone::Good);
        }
        if is_active {
            kit::badge(ui, icons::DESKTOP, "Active here", Tone::Accent);
        }
        kit::faint(ui, text::one_line(&net.id.server, 60));
    });
    if small {
        ui.horizontal_wrapped(|ui| {
            for part in [Part::Use, Part::Move, Part::Rename, Part::Remove] {
                button(ui, part, net, (is_session, is_active), blocked, edit);
            }
        });
    }
    ui.horizontal_wrapped(|ui| {
        ui.set_row_height(theme::control(ui));
        kit::faint(ui, "Machines");
        for machine in &status.machines {
            let machine = &machine.name;
            let allowed = net.machines.contains(machine);
            let (glyph, verb) = if allowed {
                (icons::CHECK_SQUARE, "Take")
            } else {
                (icons::SQUARE, "Let")
            };
            let what = if allowed {
                format!("{verb} {machine} off {name}")
            } else {
                format!("{verb} {machine} work on {name}")
            };
            let button = Button::new(machine.as_str()).icon(glyph).bare();
            if ui.add(button.named(&what).blocked(blocked)).clicked() {
                *edit = Some(Edit::Allow {
                    net: name.clone(),
                    machine: machine.clone(),
                    allowed: !allowed,
                });
            }
        }
    });
}
