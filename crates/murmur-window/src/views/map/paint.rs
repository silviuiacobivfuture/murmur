//! How agents look on the map, and text that ends where its place does.

use std::sync::Arc;

use eframe::egui::{
    Color32, CornerRadius, FontId, Galley, Pos2, Rect, Shape, Stroke, Ui, Vec2,
    text::{LayoutJob, TextWrapping},
    vec2,
};

use super::facts::{Fact, Is};
use crate::{
    icons, kit,
    theme::{self, Palette},
};

/// The size of the mark of an agent.
pub const MARK: f32 = 36.0;

pub fn warm(ui: &Ui, response: &eframe::egui::Response, rect: Rect) {
    let fill = Palette::of(ui).raised;
    let share = kit::warmth(ui, response);
    let round = CornerRadius::same(theme::RADIUS);
    ui.painter()
        .rect_filled(rect, round, fill.gamma_multiply(share));
}

/// One line of text that ends where its place does.
pub fn cut(ui: &Ui, text: &str, font: FontId, color: Color32, width: f32) -> Arc<Galley> {
    let mut job = LayoutJob::simple_singleline(text.into(), font, color);
    job.wrap = TextWrapping::truncate_at_width(width.max(0.0));
    ui.painter().layout_job(job)
}

/// Writes it with its middle at this height. Returns where it ends.
pub fn write(ui: &Ui, at: Pos2, galley: Arc<Galley>) -> f32 {
    let size = galley.size();
    let corner = at - vec2(0.0, size.y / 2.0);
    ui.painter().galley(corner, galley, Color32::PLACEHOLDER);
    at.x + size.x
}

/// An agent in its cell.
pub fn agent(ui: &Ui, one: &Fact, rect: Rect) {
    let p = Palette::of(ui);
    let middle = mark(ui, rect, one.is, one.icon);
    let x = middle.x + MARK / 2.0 + 10.0;
    let (upper, lower) = (rect.center().y - 9.0, rect.center().y + 10.0);
    // What stands after the name keeps its place.
    let after = if one.is_lead { 19.0 } else { 0.0 } + if one.subagents > 0 { 34.0 } else { 0.0 };
    let color = if one.is == Is::Off { p.soft } else { p.text };
    let width = rect.right() - 8.0 - x;
    let title = theme::medium(theme::BODY);
    let title = cut(ui, &one.title, title, color, width - after);
    let mut end = write(ui, Pos2::new(x, upper), title);
    let glyph = |glyph, color| cut(ui, glyph, theme::icon(14.0), color, 20.0);
    if one.is_lead {
        end = write(
            ui,
            Pos2::new(end + 5.0, upper),
            glyph(icons::CROWN, p.soft),
        );
    }
    if one.subagents > 0 {
        let at = Pos2::new(end + 8.0, upper);
        let end = write(ui, at, glyph(icons::TREE_STRUCTURE, p.agent));
        let count = one.subagents.to_string();
        let count = cut(ui, &count, theme::medium(theme::SMALL), p.agent, 30.0);
        write(ui, Pos2::new(end + 2.0, upper), count);
    }
    let color = match one.is {
        Is::Waits | Is::Stopped => p.warn,
        _ => p.soft,
    };
    let words = cut(ui, &one.words, theme::regular(theme::SMALL), color, width);
    write(ui, Pos2::new(x, lower), words);
}

/// The round mark, which can be told apart without its colour.
pub fn mark(ui: &Ui, rect: Rect, is: Is, glyph: &str) -> Pos2 {
    let middle = Pos2::new(rect.left() + MARK / 2.0, rect.center().y);
    dot(ui, middle, MARK, is, glyph, 18.0);
    middle
}

pub fn dot(ui: &Ui, middle: Pos2, size: f32, is: Is, glyph: &str, icon: f32) {
    let p = Palette::of(ui);
    let painter = ui.painter();
    let (fill, color) = match is {
        Is::Works | Is::Waits | Is::Stopped => (p.tone(is.tone()), p.page),
        Is::Idle => (p.raised, p.soft),
        Is::Off => (Color32::TRANSPARENT, p.faint),
    };
    match is {
        Is::Off => {
            let circle = (0..=48).map(|step| {
                let at = step as f32 / 48.0 * std::f32::consts::TAU;
                middle + Vec2::angled(at) * (size / 2.0 - 0.75)
            });
            let circle: Vec<_> = circle.collect();
            let stroke = Stroke::new(1.5, p.border);
            painter.extend(Shape::dashed_line(&circle, stroke, 3.5, 2.5));
        }
        _ => {
            painter.circle_filled(middle, size / 2.0, fill);
        }
    }
    let center = eframe::egui::Align2::CENTER_CENTER;
    painter.text(middle, center, glyph, theme::icon(icon), color);
}

