use eframe::egui::{
    self, Color32, CornerRadius, Galley, Rect, Role, Sense, Stroke, StrokeKind, Ui, Vec2,
    WidgetInfo,
};

use std::sync::Arc;

use crate::theme::{self, Palette, RADIUS};

/// The mark or picture, the word, and how wide both are together.
type Part = (Arc<Galley>, Arc<Galley>, f32);

const BETWEEN: f32 = 2.0;

/// One choice out of a few, all visible on one track. Returns the choice that
/// was clicked.
pub fn segmented<T: Copy + PartialEq>(
    ui: &mut Ui,
    options: &[(T, &str, &str)],
    current: Option<T>,
) -> Option<T> {
    segments(ui, options, current, false)
}

/// The same across the whole width.
pub fn segmented_wide<T: Copy + PartialEq>(
    ui: &mut Ui,
    options: &[(T, &str, &str)],
    current: Option<T>,
) -> Option<T> {
    segments(ui, options, current, true)
}

fn parts<T: Copy + PartialEq>(
    ui: &Ui,
    options: &[(T, &str, &str)],
    current: Option<T>,
) -> Vec<Part> {
    let unset = Color32::PLACEHOLDER;
    let part = |&(value, glyph, name): &(T, &str, &str)| {
        // The mark shows the choice without relying on its colour.
        let mark = match current == Some(value) {
            true => crate::icons::CHECK,
            false => glyph,
        };
        let painter = ui.painter();
        let icon = painter.layout_no_wrap(mark.into(), theme::icon(theme::ICON), unset);
        let word = painter.layout_no_wrap(name.into(), theme::medium(theme::BODY), unset);
        let width = icon.size().x + word.size().x + 6.0 + 26.0;
        (icon, word, width)
    };
    options.iter().map(part).collect()
}

/// Where each one lies. What does not fit continues below.
fn places(widths: &[f32], height: f32, space: f32) -> (Vec<Rect>, Vec2) {
    let mut at = Vec2::ZERO;
    let mut widest: f32 = 0.0;
    let mut all = Vec::new();
    for width in widths {
        let width = width.min(space);
        if at.x > 0.0 && at.x + width > space + 0.5 {
            at = Vec2::new(0.0, at.y + height + BETWEEN);
        }
        all.push(Rect::from_min_size(at.to_pos2(), Vec2::new(width, height)));
        widest = widest.max(at.x + width);
        at.x += width + BETWEEN;
    }
    (all, Vec2::new(widest, at.y + height))
}

fn segments<T: Copy + PartialEq>(
    ui: &mut Ui,
    options: &[(T, &str, &str)],
    current: Option<T>,
    is_wide: bool,
) -> Option<T> {
    let p = Palette::of(ui);
    let is_small = theme::is_small(ui);
    // A finger needs the room more than the track.
    let (inset, height, round) = match is_small {
        true => (0.0, theme::pressable(ui, 0.0), RADIUS + 1),
        false => (3.0, 28.0, 6),
    };
    let parts = parts(ui, options, current);
    let space = ui.available_width() - 2.0 * inset;
    let count = options.len().max(1) as f32;
    let equal = (space - BETWEEN * (count - 1.0)) / count;
    let fits = is_wide && parts.iter().all(|part| part.2 <= equal);
    let widths: Vec<_> = parts
        .iter()
        .map(|part| if fits { equal } else { part.2 })
        .collect();
    let (places, size) = places(&widths, height, space);
    let (space, track) = ui.allocate_space(size + Vec2::splat(2.0 * inset));
    ui.painter()
        .rect_filled(track, CornerRadius::same(RADIUS + 1), p.raised);
    let start = track.min.to_vec2() + Vec2::splat(inset);
    let mut chosen = None;
    for ((&(value, _, name), place), (icon, word, width)) in options.iter().zip(places).zip(parts) {
        let rect = place.translate(start);
        let selected = current == Some(value);
        let id = space.with(("segment", name));
        let response = ui.interact(rect, id, Sense::click());
        response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, selected, name));
        let warm = super::button::warmth(ui, &response);
        let (fill, line, color) = match selected {
            true => (p.card, p.border, p.text),
            false if warm > 0.0 => (p.over(warm * 0.8), Color32::TRANSPARENT, p.text),
            false => (Color32::TRANSPARENT, Color32::TRANSPARENT, p.soft),
        };
        let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        let stroke = Stroke::new(1.0, line);
        painter.rect(
            rect,
            CornerRadius::same(round),
            fill,
            stroke,
            StrokeKind::Inside,
        );
        let middle = |height: f32| rect.center().y - height / 2.0;
        let left = rect.center().x - (width - 26.0).min(rect.width() - 12.0) / 2.0;
        let word_left = left + icon.size().x + 6.0;
        painter.galley(egui::pos2(left, middle(icon.size().y)), icon, color);
        painter.galley(egui::pos2(word_left, middle(word.size().y)), word, color);
        super::focus_ring(ui, &response, round);
        if response.has_focus() {
            super::marks::note_choice(ui.ctx(), response.id);
        }
        if response.clicked() && !selected {
            chosen = Some(value);
        }
    }
    chosen
}
