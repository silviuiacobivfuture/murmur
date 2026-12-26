//! The networks this session may live on, as part of the settings.

use eframe::egui::{Align, Layout, Ui};
use murmur_proto::{NetInfo, Nets, Status};

use crate::{
    app::App,
    icons,
    kit::{self, Button, icon_button},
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
        kit::line(ui, theme::CONTROL, |ui| {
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
    kit::line(ui, theme::CONTROL, |ui| {
        kit::right(ui, |ui| {
            ui.add_enabled_ui(blocked.is_none(), |ui| {
                let stop = format!("Stop trusting {name}");
                if !is_session && icon_button(ui, icons::X, &stop).clicked() {
                    *edit = Some(Edit::Remove(name.clone()));
                }
                let rename = format!("Rename the net {name}");
                if icon_button(ui, icons::PENCIL_SIMPLE, &rename).clicked() {
                    *edit = Some(Edit::Rename(name.clone()));
                }
            });
            if !is_session {
                let label = format!("Move the session to {name}");
                let button = Button::new("Move session here").named(&label);
                if ui.add(button.blocked(blocked)).clicked() {
                    *edit = Some(Edit::Move(name.clone()));
                }
            }
            if !is_active {
                let label = format!("Switch this machine to {name}");
                let button = Button::new("Switch").named(&label);
                if ui.add(button.blocked(blocked)).clicked() {
                    *edit = Some(Edit::Use(name.clone()));
                }
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                kit::text(ui, name.as_str(), theme::medium(theme::BODY), None);
                if is_session {
                    kit::badge(ui, icons::CHECK_CIRCLE, "Session", Tone::Good);
                }
                if is_active {
                    kit::badge(ui, icons::DESKTOP, "Active here", Tone::Accent);
                }
                kit::faint(ui, text::one_line(&net.id.server, 60));
            });
        });
    });
    ui.horizontal_wrapped(|ui| {
        ui.set_row_height(theme::CONTROL);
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
            let button = Button::new(machine.as_str()).icon(glyph).small().bare();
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
