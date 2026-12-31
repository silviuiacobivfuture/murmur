use eframe::egui::{Color32, CornerRadius, Rect, Role, Sense, Ui, Vec2, WidgetInfo, pos2, vec2};

use crate::theme::{self, Palette, RADIUS};

/// Between two words.
const BETWEEN: f32 = 24.0;

/// One choice out of a few, all visible. The chosen one has a line under its
/// word. Returns the choice that was clicked.
pub fn segmented<T: Copy + PartialEq>(
    ui: &mut Ui,
    options: &[(T, &str)],
    current: Option<T>,
) -> Option<T> {
    let p = Palette::of(ui);
    // Behind their name, which is no choice.
    if ui.cursor().left() > ui.max_rect().left() + 1.0 {
        ui.add_space(12.0);
    }
    let height = theme::pressable(ui, theme::CONTROL);
    let font = theme::medium(theme::BODY);
    let unset = Color32::PLACEHOLDER;
    let words: Vec<_> = options
        .iter()
        .map(|(_, name)| {
            ui.painter()
                .layout_no_wrap((*name).into(), font.clone(), unset)
        })
        .collect();
    let widths: Vec<_> = words.iter().map(|word| word.size().x).collect();
    let (places, size) = places(&widths, height, ui.available_width());
    let (space, all) = ui.allocate_space(size);
    let mut chosen = None;
    for ((&(value, name), place), word) in options.iter().zip(places).zip(words) {
        let place = place.translate(all.min.to_vec2());
        let selected = current == Some(value);
        // A finger is wider than a short word.
        let rect = place.expand2(vec2(BETWEEN / 2.0 - 2.0, 0.0));
        let response = ui.interact(rect, space.with(("segment", name)), Sense::click());
        response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, selected, name));
        let color = match selected || response.hovered() {
            true => p.text,
            false => p.soft,
        };
        let painter = ui.painter().with_clip_rect(place.intersect(ui.clip_rect()));
        let top = place.center().y - word.size().y / 2.0;
        if selected {
            let line = Rect::from_min_max(
                pos2(place.left(), place.bottom() - 5.5),
                pos2(place.left() + word.size().x, place.bottom() - 3.0),
            );
            painter.rect_filled(line, CornerRadius::same(2), p.accent);
        }
        painter.galley(pos2(place.left(), top), word, color);
        super::focus_ring(
            ui,
            &response
                .clone()
                .with_new_rect(place.expand2(vec2(6.0, 0.0))),
            RADIUS,
        );
        if response.has_focus() {
            super::marks::note_choice(ui.ctx(), response.id);
        }
        if response.clicked() && !selected {
            chosen = Some(value);
        }
    }
    chosen
}

/// Where each one lies. What does not fit continues below.
fn places(widths: &[f32], height: f32, space: f32) -> (Vec<Rect>, Vec2) {
    let mut at = Vec2::ZERO;
    let mut widest: f32 = 0.0;
    let mut all = Vec::new();
    for width in widths {
        let width = width.min(space);
        if at.x > 0.0 && at.x + width > space + 0.5 {
            at = vec2(0.0, at.y + height);
        }
        all.push(Rect::from_min_size(at.to_pos2(), vec2(width, height)));
        widest = widest.max(at.x + width);
        at.x += width + BETWEEN;
    }
    (all, vec2(widest, at.y + height))
}
