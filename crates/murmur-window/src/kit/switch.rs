//! A switch that says in a word whether it is on.

use eframe::egui::{CornerRadius, Role, Sense, Stroke, StrokeKind, Ui, WidgetInfo, pos2, vec2};

use crate::theme::{self, Palette};

const TRACK: (f32, f32) = (44.0, 26.0);

/// Returns whether it was pressed. `blocked` says why that does nothing.
pub fn switch(ui: &mut Ui, name: &str, is_on: bool, blocked: Option<&str>) -> bool {
    let p = Palette::of(ui);
    let size = vec2(84.0, theme::pressable(ui, 32.0));
    let sense = match blocked {
        None => Sense::click(),
        Some(_) => Sense::focusable_noninteractive(),
    };
    let (rect, mut response) = ui.allocate_exact_size(size, sense);
    let is_free = blocked.is_none();
    response.widget_info(|| WidgetInfo::selected(Role::Switch, is_free, is_on, name));
    let share = ui.ctx().animate_bool_with_time(response.id, is_on, 0.09);
    let faded = |color: eframe::egui::Color32| match is_free {
        true => color,
        false => color.gamma_multiply(0.55),
    };
    let track = eframe::egui::Rect::from_min_size(
        pos2(rect.left(), rect.center().y - TRACK.1 / 2.0),
        vec2(TRACK.0, TRACK.1),
    );
    let round = CornerRadius::same(13);
    let (fill, knob) = match is_on {
        true => (p.accent, p.on_accent),
        false => (p.selected, p.soft),
    };
    let painter = ui.painter();
    painter.rect_filled(track, round, faded(fill));
    if !is_on {
        let edge = Stroke::new(1.5, faded(p.border));
        painter.rect_stroke(track, round, edge, StrokeKind::Inside);
    }
    let at = pos2(track.left() + 13.0 + 18.0 * share, track.center().y);
    painter.circle_filled(at, 9.0, faded(knob));
    painter.text(
        pos2(track.right() + 8.0, rect.center().y),
        eframe::egui::Align2::LEFT_CENTER,
        if is_on { "On" } else { "Off" },
        theme::medium(theme::SMALL),
        faded(if is_on { p.text } else { p.soft }),
    );
    super::focus_ring(ui, &response, theme::RADIUS);
    if let Some(reason) = blocked {
        response = response.on_hover_text(reason);
    }
    response.clicked()
}
