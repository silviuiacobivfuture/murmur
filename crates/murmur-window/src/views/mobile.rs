//! The web page, the devices that are signed in there, and which machine serves it, as part
//! of the settings.

use eframe::egui::{Align, Layout, Ui};
use murmur_proto::{Device, PageAsk, Request, Status};

use super::serving;
use crate::{
    action::Action,
    app::App,
    icons,
    kit::{self, Button},
    overlays::{Overlay, confirm::Confirm, on_phone::OnPhone},
    text,
    theme::{self, Tone},
};

pub fn show(app: &mut App, ui: &mut Ui, status: &Status) {
    let blocked = app.model.blocked();
    let page = serving::address(status);
    // It is on for all machines, also while it is on its way to another one.
    let on = page.is_some() || status.roles.page.as_ref().is_some_and(|page| page.on);
    kit::controls(ui, |ui| {
        kit::right(ui, |ui| {
            let busy = app.is_pending(|action| matches!(action, Action::Web(_)));
            let blocked = blocked.or(busy.then_some("Already changing"));
            let label = if on { "Turn off" } else { "Turn on" };
            if ui.add(Button::new(label).blocked(blocked)).clicked() {
                turn(app, on);
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                match on {
                    true => kit::badge(ui, icons::CHECK_CIRCLE, "On", Tone::Good),
                    false => kit::badge(ui, icons::CIRCLE_DASHED, "Off", Tone::Plain),
                };
                let line = page.map_or_else(
                    || match on {
                        true => "No machine serves it now".into(),
                        false => "Nothing is reachable from a phone".into(),
                    },
                    |url| text::one_line(url, 200),
                );
                kit::text(ui, line, theme::regular(theme::BODY), None);
            });
        });
    });
    // Also on a machine that does not serve the page: the Human may sit there.
    if on && !super::phone_reach::show(ui, status) && status.web.is_some() {
        kit::note(ui, visit(status));
    }
    let open = Button::new("Open the page on a phone")
        .icon(icons::QR_CODE)
        .blocked(blocked);
    if ui.add(open).clicked() {
        app.overlay = Some(Overlay::OnPhone(OnPhone::new(status.phones.clone())));
    }
    devices(app, ui, status, blocked);
    serving::show(app, ui, status);
}

/// Turning it off ends it for every device, so that is asked first.
fn turn(app: &mut App, is_on: bool) {
    let (action, request) = (Action::Web(!is_on), Request::SetWeb { enabled: !is_on });
    if !is_on {
        app.act(action, request);
        return;
    }
    app.overlay = Some(Overlay::Confirm(Confirm::act(
        "Turn off the web page?".into(),
        "The page then stops working on every device and on all your machines. You can turn it \
         on again here. Devices stay signed in."
            .into(),
        "Turn off",
        action,
        request,
    )));
}

fn devices(app: &mut App, ui: &mut Ui, status: &Status, blocked: Option<&str>) {
    kit::controls(ui, |ui| {
        kit::right(ui, |ui| {
            let all = Button::new("End all").icon(icons::X).blocked(blocked);
            if !status.phones.is_empty() && ui.add(all).clicked() {
                let ask = PageAsk::EndAll { keep: None };
                app.overlay = Some(Overlay::Confirm(Confirm::act(
                    "End all devices?".into(),
                    "Each of them loses access at once, on all your machines. Somebody who knows \
                     the password can sign in again, so change it if it is not secret any more."
                        .into(),
                    "End all",
                    Action::Page(ask.clone()),
                    Request::Page(ask),
                )));
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                kit::text(ui, "Signed-in devices", theme::medium(theme::BODY), None);
                if status.phones.is_empty() {
                    kit::faint(ui, "None");
                }
            });
        });
    });
    for phone in &status.phones {
        kit::controls(ui, |ui| {
            kit::icon(ui, icons::DEVICE_MOBILE, theme::ICON_LIST, Tone::Plain);
            kit::right(ui, |ui| {
                ui.push_id(phone, |ui| {
                    let name = format!("End {phone}");
                    let end = Button::new("End")
                        .icon(icons::X)
                        .named(&name)
                        .blocked(blocked);
                    if ui.add(end).clicked() {
                        app.overlay = Some(Overlay::Confirm(Confirm::act(
                            format!("End the device {phone}?"),
                            "It loses access at once, on all your machines. To use it again, sign \
                             in there with the password."
                                .into(),
                            "End device",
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
                        kit::faint(ui, signed_in(device));
                    }
                });
            });
        });
    }
    kit::note(
        ui,
        "A device that is signed in gets into the page of all your machines. It signs out by \
         itself after 30 days without use.",
    );
}

fn signed_in(device: &Device) -> String {
    let now = text::now();
    let mut all = Vec::new();
    if device.since > 0 {
        let since = text::when(device.since, now);
        all.push(match &device.through {
            Some(machine) => format!("Signed in {since} on {machine}"),
            None => format!("Signed in {since}"),
        });
    }
    all.extend(
        device
            .used
            .map(|used| format!("Used {}", text::when(used, now))),
    );
    all.join(" · ")
}

/// Tells a phone that cannot connect from one that did not sign in.
fn visit(status: &Status) -> String {
    match status.visits.first() {
        Some(visit) => format!(
            "Last opened from {}, {} ago.",
            visit.address,
            text::span(visit.at, text::now())
        ),
        None => "No other device has opened it yet.".into(),
    }
}
