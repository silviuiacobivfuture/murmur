//! The web page and its phones, as part of the settings.

use eframe::egui::{Align, Layout, Ui};
use murmur_proto::{Device, Request, Status};

use crate::{
    action::Action,
    app::App,
    icons,
    kit::{self, Button},
    overlays::{Overlay, confirm::Confirm, pair::Pair},
    text,
    theme::{self, Tone},
};

pub fn show(app: &mut App, ui: &mut Ui, status: &Status) {
    let blocked = app.model.blocked();
    let page = status.web.as_ref().or(status.roles.page_url.as_ref());
    let on = page.is_some();
    kit::controls(ui, |ui| {
        kit::right(ui, |ui| {
            let busy = app.is_pending(|action| matches!(action, Action::Web(_)));
            let blocked = blocked.or(busy.then_some("Already changing"));
            let label = if on { "Turn off" } else { "Turn on" };
            if ui.add(Button::new(label).blocked(blocked)).clicked() {
                app.act(Action::Web(!on), Request::SetWeb { enabled: !on });
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                match on {
                    true => kit::badge(ui, icons::CHECK_CIRCLE, "On", Tone::Good),
                    false => kit::badge(ui, icons::CIRCLE_DASHED, "Off", Tone::Plain),
                };
                let line = page.map_or_else(
                    || "Nothing is reachable from a phone".into(),
                    |url| text::one_line(url, 200),
                );
                kit::text(ui, line, theme::regular(theme::BODY), None);
            });
        });
    });
    if status.web.is_some() {
        kit::note(ui, visit(status));
    }
    kit::divider(ui);
    kit::controls(ui, |ui| {
        kit::right(ui, |ui| {
            let off = (!on).then_some("Turn on the web page first");
            let pair = Button::new("Pair a phone")
                .icon(icons::QR_CODE)
                .blocked(blocked.or(off));
            if ui.add(pair).clicked() {
                app.overlay = Some(Overlay::Pair(Pair::new(status.phones.clone())));
                app.act(Action::Pair, Request::PairPhone);
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                kit::text(ui, "Paired devices", theme::medium(theme::BODY), None);
                if status.phones.is_empty() {
                    kit::faint(ui, "None. Each is paired once by scanning a code");
                }
            });
        });
    });
    for phone in &status.phones {
        kit::controls(ui, |ui| {
            kit::icon(ui, icons::DEVICE_MOBILE, theme::ICON_LIST, Tone::Plain);
            kit::right(ui, |ui| {
                ui.push_id(phone, |ui| {
                    let remove = Button::new("Remove").icon(icons::TRASH).blocked(blocked);
                    if ui.add(remove).clicked() {
                        app.overlay = Some(Overlay::Confirm(Confirm::act(
                            format!("Remove the device {phone}?"),
                            "It loses access at once and must be paired again to come back.".into(),
                            "Remove device",
                            Action::Revoke(phone.clone()),
                            Request::RevokePhone {
                                phone: phone.clone(),
                            },
                        )));
                    }
                });
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    kit::text(ui, phone.as_str(), theme::regular(theme::BODY), None);
                    if let Some(device) = status.devices.iter().find(|one| one.name == *phone) {
                        kit::faint(ui, paired(device));
                    }
                });
            });
        });
    }
    if on {
        addresses(ui, status);
    }
}

/// Where the page would be if this machine is off, for a browser that did not
/// keep it.
fn addresses(ui: &mut Ui, status: &Status) {
    let others = status
        .machines
        .iter()
        .filter(|machine| !machine.is_this && !machine.is_foreign);
    let pages: Vec<_> = others
        .filter_map(|machine| {
            let roles = machine.facts.as_ref()?.roles.as_ref()?;
            let url = roles.page_url.as_ref().filter(|_| roles.able)?;
            Some((&machine.name, url))
        })
        .collect();
    if pages.is_empty() {
        return;
    }
    kit::divider(ui);
    kit::text(
        ui,
        "If this machine is off",
        theme::medium(theme::BODY),
        None,
    );
    kit::note(
        ui,
        "Paired devices then find the machine that took over by themselves. If a browser only \
         shows its own error, open one of these. You can put them on the home screen as well.",
    );
    for (machine, url) in pages {
        kit::controls(ui, |ui| {
            kit::icon(ui, icons::DESKTOP, theme::ICON_LIST, Tone::Plain);
            kit::right(ui, |ui| {
                ui.push_id(machine, |ui| {
                    let name = format!("Copy the address of {machine}");
                    let copy = Button::new("Copy").icon(icons::COPY).small().named(&name);
                    if ui.add(copy).clicked() {
                        ui.ctx().copy_text(url.clone());
                    }
                });
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    kit::text(ui, machine.as_str(), theme::regular(theme::BODY), None);
                    kit::faint(ui, text::one_line(url, 200));
                });
            });
        });
    }
}

/// Shows a device that somebody let in without the Human.
fn paired(device: &Device) -> String {
    let since = text::when(device.since, text::now());
    match &device.through {
        Some(machine) => format!("Paired {since} through {machine}"),
        None => format!("Paired {since}"),
    }
}

/// Tells a phone that cannot connect from one that is not paired.
fn visit(status: &Status) -> String {
    match status.visits.first() {
        Some(visit) => format!(
            "Last opened from {}, {} ago.",
            visit.address,
            text::span(visit.at, text::now())
        ),
        None => "No other device has opened it yet. If a phone cannot, run `murmur web` in a \
                 terminal: it says why."
            .into(),
    }
}
