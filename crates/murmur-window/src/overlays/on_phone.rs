//! Shows the address of the page, for another device. It is no secret: whoever opens it
//! has to sign in.

use eframe::egui::{Color32, Label as Text, Rect, RichText, Sense, Ui, Vec2, pos2};
use murmur_core::Label;
use murmur_proto::Request;
use qrcodegen::{QrCode, QrCodeEcc};

use super::Next;
use crate::{
    action::Action,
    app::App,
    icons,
    kit::{self, Button},
    text,
    theme::{self, Tone},
    views::{phone_reach, serving},
};

const SIDE: f32 = 260.0;
/// The empty border that scanners need, in modules.
const QUIET: i32 = 4;

pub struct OnPhone {
    /// Signed in before this was opened, to notice a new one.
    known: Vec<Label>,
    /// The address of the page, and its picture.
    shown: Option<(String, Option<QrCode>)>,
}

impl OnPhone {
    pub fn new(known: Vec<Label>) -> Self {
        Self { known, shown: None }
    }

    pub fn show(&mut self, app: &mut App, ui: &mut Ui) -> Next {
        if super::title(ui, "Open the page on a phone") {
            return Next::Close;
        }
        let Some(status) = app.model.status.clone() else {
            return Next::Stay;
        };
        // The page can go to another machine while this is open.
        let url = serving::address(&status);
        if self.shown.as_ref().map(|(url, _)| url) != url {
            self.shown = url.map(|url| {
                let code = QrCode::encode_text(url, QrCodeEcc::Medium).ok();
                (url.clone(), code)
            });
        }
        let Some((url, code)) = &self.shown else {
            let page = status.roles.page.as_ref();
            if page.is_some_and(|page| page.on) {
                let why = page.and_then(|page| page.nobody());
                kit::note(ui, why.unwrap_or("No machine serves it now"));
            } else {
                turn_on(app, ui);
            }
            return Next::Stay;
        };
        kit::note(
            ui,
            "Scan this with the phone's camera. The phone must be in the same tailnet. Then type \
             the password of murmur there.",
        );
        let fresh = status.phones.iter().filter(|one| !self.known.contains(one));
        let fresh: Vec<_> = fresh.map(Label::as_str).collect();
        // Above the picture, and before the phone tries: one outside the tailnet
        // shows only a blank page.
        if fresh.is_empty() {
            phone_reach::show(ui, &status);
        }
        ui.vertical_centered(|ui| {
            if let Some(code) = code {
                paint(ui, code);
            }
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
        if !fresh.is_empty() {
            ui.horizontal_top(|ui| {
                kit::icon(ui, icons::CHECK_CIRCLE, theme::ICON_LIST, Tone::Good);
                kit::note(ui, format!("{} signed in", fresh.join(", ")));
            });
        }
        Next::Stay
    }
}

/// Off, so that there is no address yet. Once the page is on, this sheet shows it.
fn turn_on(app: &mut App, ui: &mut Ui) {
    kit::note(
        ui,
        "The web page is off. Turn it on to use murmur on your phone. Only devices in your \
         tailnet can open it, and each has to sign in with the password.",
    );
    let busy = app.is_pending(|action| matches!(action, Action::Web(_)));
    let busy = busy.then_some("The page starts now");
    let on = Button::new("Turn on and show").icon(icons::QR_CODE);
    let on = on.primary().blocked(app.model.blocked().or(busy));
    if ui.add(on).clicked() {
        app.act(Action::Web(true), Request::SetWeb { enabled: true });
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
        eframe::egui::WidgetInfo::labeled(eframe::egui::Role::Image, true, "Picture of the address")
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
