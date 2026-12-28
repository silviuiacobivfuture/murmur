//! The web page and its phones, as part of the settings.

use eframe::egui::{Align, Layout, Ui};
use murmur_proto::{Request, Status};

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
            // Only where the page is.
            let off = match (on, &status.web) {
                (false, _) => Some("Turn on the web page first"),
                (true, None) => Some("Do this on the machine that serves the page"),
                (true, Some(_)) => None,
            };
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
                });
            });
        });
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
