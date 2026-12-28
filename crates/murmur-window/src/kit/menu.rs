use eframe::egui::{self, CornerRadius, Role, Sense, Ui, Vec2, WidgetInfo};

use crate::{
    icons,
    theme::{self, CONTROL, Palette, RADIUS},
};

/// How wide the choices of every menu are, on windows that have the room.
const WIDTH: f32 = 342.0;

/// Goes first in a menu.
pub fn menu(ui: &mut Ui) {
    let room = ui.ctx().content_rect().width() - 32.0;
    ui.set_width(WIDTH.min(room));
    ui.spacing_mut().item_spacing.y = 0.0;
}

/// One choice of a menu, with what it means below. Returns whether it was
/// chosen.
pub fn choice(ui: &mut Ui, selected: bool, enabled: bool, name: &str, about: &str) -> bool {
    let p = Palette::of(ui);
    let width = ui.available_width();
    let left = 8.0 + theme::ICON + 8.0;
    let color = if enabled { p.text } else { p.faint };
    let painter = ui.painter();
    let title = painter.layout_no_wrap(name.into(), theme::medium(theme::BODY), color);
    let small = theme::regular(theme::SMALL);
    let color = if enabled { p.soft } else { p.faint };
    let about = painter.layout(about.into(), small, color, width - left - 8.0);
    let padding = if theme::is_small(ui) { 10.0 } else { 6.0 };
    let height = title.size().y + about.size().y + 2.0 * padding;
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height.max(CONTROL)), sense);
    response.widget_info(|| WidgetInfo::selected(Role::MenuItemRadio, enabled, selected, name));
    let fill = match (selected, enabled && response.hovered()) {
        (true, _) => p.selected,
        (false, true) => p.raised,
        (false, false) => egui::Color32::TRANSPARENT,
    };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(RADIUS), fill);
    let top = rect.top() + padding;
    if selected {
        painter.text(
            egui::pos2(rect.left() + 8.0, top + title.size().y / 2.0),
            egui::Align2::LEFT_CENTER,
            icons::CHECK,
            theme::icon(theme::ICON),
            p.text,
        );
    }
    let below = top + title.size().y;
    painter.galley(egui::pos2(rect.left() + left, top), title, p.text);
    painter.galley(egui::pos2(rect.left() + left, below), about, p.soft);
    super::focus_ring(ui, &response, RADIUS);
    response.clicked()
}
