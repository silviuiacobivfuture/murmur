//! Shows the code that pairs a phone.

use std::time::Duration;

use eframe::egui::{Color32, Label as Text, Rect, RichText, Sense, Ui, Vec2, pos2};
use murmur_core::Label;
use murmur_proto::{Failure, Reply, Request};
use qrcodegen::{QrCode, QrCodeEcc};

use super::Next;
use crate::{
    action::Action,
    app::App,
    icons,
    kit::{self, Button},
    text,
    theme::{self, Tone},
    views,
};

const SIDE: f32 = 260.0;
/// The empty border that scanners need, in modules.
const QUIET: i32 = 4;

enum State {
    Waiting,
    Ready {
        url: String,
        expires: u64,
        code: Option<QrCode>,
    },
    Failed(Failure),
}

pub struct Pair {
    state: State,
    /// Paired before this was opened, to notice the new one.
    known: Vec<Label>,
    since: u64,
}

impl Pair {
    pub fn new(known: Vec<Label>) -> Self {
        Self {
            state: State::Waiting,
            known,
            since: text::now(),
        }
    }

    pub fn answered(&mut self, result: Result<Reply, Failure>) {
        self.state = match result {
            Ok(Reply::PairCode { url, expires }) => State::Ready {
                code: QrCode::encode_text(&url, QrCodeEcc::Medium).ok(),
                url,
                expires,
            },
            Ok(_) => State::Failed(murmur_client::ClientError::Malformed.failure()),
            Err(failure) => State::Failed(failure),
        };
    }

    pub fn newly_paired(&self, phones: &[Label]) -> Option<Label> {
        phones
            .iter()
            .find(|phone| !self.known.contains(phone))
            .cloned()
    }

    pub fn show(&mut self, app: &mut App, ui: &mut Ui) -> Next {
        if super::title(ui, "Pair a phone") {
            return Next::Close;
        }
        let left = match &self.state {
            State::Ready { expires, .. } => expires.saturating_sub(text::now()),
            _ => 0,
        };
        let arrived = app
            .model
            .status
            .as_ref()
            .is_some_and(|status| status.visits.iter().any(|visit| visit.at >= self.since));
        let mut renew = false;
        match &self.state {
            State::Waiting => {
                kit::note(ui, "Creating a code");
            }
            State::Failed(failure) => {
                kit::text(
                    ui,
                    &failure.message,
                    theme::medium(theme::BODY),
                    Some(Tone::Bad),
                );
                kit::note(ui, format!("Why: {}", text::clean(&failure.why)));
                kit::note(ui, format!("Fix: {}", text::clean(&failure.fix)));
                renew = ui.add(Button::new("Try again")).clicked();
            }
            State::Ready { .. } if left == 0 => {
                kit::icon(ui, icons::HOURGLASS, 28.0, Tone::Warn);
                kit::note(
                    ui,
                    "This code has expired. Codes work once and only for a short time.",
                );
                renew = ui
                    .add(Button::new("New code").icon(icons::QR_CODE).primary())
                    .clicked();
            }
            State::Ready { url, code, .. } => {
                kit::note(
                    ui,
                    "Scan this with the phone's camera. The phone must be in the same tailnet.",
                );
                // Above the code, and before the phone tries: one outside the tailnet
                // shows only a blank page.
                if let Some(status) = app.model.status.clone().filter(|_| !arrived) {
                    views::phone_reach::show(ui, &status);
                }
                ui.vertical_centered(|ui| {
                    if let Some(code) = code {
                        paint(ui, code);
                    }
                    let seconds = left.div_ceil(1000);
                    let remaining = format!("Valid for {}:{:02}", seconds / 60, seconds % 60);
                    kit::text(ui, remaining, theme::medium(theme::BODY), None);
                    ui.add(
                        Text::new(RichText::new(text::clean(url)).small())
                            .wrap()
                            .selectable(true),
                    );
                    if ui
                        .add(Button::new("Copy address").icon(icons::COPY).small())
                        .clicked()
                    {
                        ui.ctx().copy_text(url.clone());
                    }
                });
                if arrived {
                    kit::note(ui, "A device opened the page. Confirm on it to pair it.");
                }
                // The countdown needs one frame a second while it is visible.
                ui.ctx().request_repaint_after(Duration::from_secs(1));
            }
        }
        if renew && app.act(Action::Pair, Request::PairPhone) {
            self.state = State::Waiting;
        }
        Next::Stay
    }
}

/// Always dark on white, because scanners expect it.
fn paint(ui: &mut Ui, code: &QrCode) {
    let count = code.size() + 2 * QUIET;
    // Whole pixels keep the edges sharp.
    let scale = ui.pixels_per_point();
    let module = (SIDE * scale / count as f32).floor().max(1.0) / scale;
    let (rect, response) =
        ui.allocate_exact_size(Vec2::splat(module * count as f32), Sense::hover());
    response.widget_info(|| {
        eframe::egui::WidgetInfo::labeled(eframe::egui::Role::Image, true, "Pairing code")
    });
    let origin = (rect.min.to_vec2() * scale).round() / scale;
    let painter = ui.painter();
    painter.rect_filled(rect, 6.0, Color32::WHITE);
    for y in 0..code.size() {
        for x in (0..code.size()).filter(|&x| code.get_module(x, y)) {
            let corner = pos2((x + QUIET) as f32 * module, (y + QUIET) as f32 * module) + origin;
            let square = Rect::from_min_size(corner, Vec2::splat(module));
            painter.rect_filled(square, 0.0, Color32::BLACK);
        }
    }
}
