//! What a view says that has nothing to show.

use eframe::egui::{self, Color32, Stroke, Ui, Vec2};

use super::note;
use crate::{
    herdr::look,
    theme::{self, Palette},
};

/// What an empty list says: what belongs here and how to get it.
pub fn empty(ui: &mut Ui, glyph: &str, title: &str, help: &str) {
    ui.vertical_centered(|ui| {
        let above = if look::is_on(ui) { 0.0 } else { 0.14 };
        ui.add_space((ui.available_height() * above).clamp(12.0, 130.0));
        if !look::is_on(ui) {
            drawing(ui, glyph);
            ui.add_space(8.0);
        }
        let words = egui::RichText::new(title).font(theme::bold(20.0));
        ui.add(egui::Label::new(words.color(Palette::of(ui).text)).wrap());
        let width = 440.0_f32.min(ui.available_width());
        ui.allocate_ui(Vec2::new(width, 0.0), |ui| note(ui, help));
    });
}

/// Two who are there and one who works, with what is missing in the middle of one.
fn drawing(ui: &mut Ui, glyph: &str) {
    let p = Palette::of(ui);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(180.0, 112.0), egui::Sense::hover());
    let at = |x, y| rect.min + Vec2::new(x, y);
    let painter = ui.painter();
    let way = [at(46.0, 72.0), at(90.0, 8.0), at(134.0, 60.0)];
    let stroke = Stroke::new(2.0, p.faint);
    painter.add(egui::epaint::QuadraticBezierShape::from_points_stroke(
        way,
        false,
        Color32::TRANSPARENT,
        stroke,
    ));
    painter.circle_filled(at(36.0, 82.0), 22.0, p.raised);
    painter.circle_filled(at(144.0, 74.0), 22.0, p.raised);
    painter.circle_filled(at(90.0, 32.0), 14.0, p.agent);
    let middle = egui::Align2::CENTER_CENTER;
    painter.text(at(144.0, 74.0), middle, glyph, theme::icon(24.0), p.soft);
}
