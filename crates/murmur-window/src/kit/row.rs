use eframe::egui::{
    self, Align, CornerRadius, Id, Layout, Response, Role, Sense, Ui, UiBuilder, Vec2, WidgetInfo,
};

use crate::theme::{Palette, RADIUS};

/// A clickable line in a list. Buttons inside it keep working.
pub struct Row<'a> {
    pub id: Id,
    pub height: f32,
    pub selected: bool,
    /// How far the highlight goes beyond the contents, which then line up with
    /// the text around the row.
    pub bleed: f32,
    /// Names the row for screen readers.
    pub name: &'a str,
}

/// Shows a row as wide as the list. The contents are laid out from left to right.
pub fn row(ui: &mut Ui, row: &Row<'_>, contents: impl FnOnce(&mut Ui)) -> Response {
    let (_, rect) = ui.allocate_space(Vec2::new(ui.available_width(), row.height));
    let rect = rect.expand2(Vec2::new(row.bleed, 0.0));
    let response = ui.interact(rect, row.id, Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::ListItem, true, row.selected, row.name));
    if !ui.is_rect_visible(rect) {
        super::focus_ring(ui, &response, RADIUS);
        return response;
    }
    let p = Palette::of(ui);
    let radius = CornerRadius::same(RADIUS);
    if row.selected {
        ui.painter().rect_filled(rect, radius, p.selected);
        // A bar as well as a colour marks the selection.
        let bar = egui::Rect::from_min_size(
            rect.min + Vec2::new(0.0, 8.0),
            Vec2::new(3.0, rect.height() - 16.0),
        );
        ui.painter()
            .rect_filled(bar, CornerRadius::same(2), p.accent);
    } else if response.hovered() {
        ui.painter().rect_filled(rect, radius, p.raised);
    }
    let inner = rect.shrink2(Vec2::new(10.0, 0.0));
    let mut child = ui.new_child(
        UiBuilder::new()
            .id_salt(row.id)
            .max_rect(inner)
            .layout(Layout::left_to_right(Align::Center)),
    );
    child.shrink_clip_rect(rect);
    contents(&mut child);
    super::focus_ring(ui, &response, RADIUS);
    response
}
