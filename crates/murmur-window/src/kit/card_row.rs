//! A card that opens as a whole.

use eframe::egui::{
    Align, CornerRadius, Id, Layout, Response, Role, Sense, Stroke, StrokeKind, Ui, UiBuilder,
    Vec2, WidgetInfo,
};

use crate::theme::{self, Palette};

/// Around the contents.
const INSIDE: Vec2 = Vec2::new(16.0, 12.0);

pub struct CardRow<'a> {
    pub id: Id,
    /// Of the contents.
    pub height: f32,
    /// Names it for screen readers.
    pub name: &'a str,
    /// Why it cannot be opened now.
    pub blocked: Option<&'a str>,
}

impl CardRow<'_> {
    pub fn show(self, ui: &mut Ui, contents: impl FnOnce(&mut Ui)) -> Response {
        let size = Vec2::new(ui.available_width(), self.height + 2.0 * INSIDE.y);
        let (_, rect) = ui.allocate_space(size);
        let enabled = self.blocked.is_none();
        let sense = match enabled {
            true => Sense::click(),
            false => Sense::hover(),
        };
        let response = ui.interact(rect, self.id, sense);
        response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, self.name));
        super::marks::note(ui, self.id, rect, false);
        let p = Palette::of(ui);
        let radius = CornerRadius::same(theme::ROUND);
        let fill = match enabled && response.hovered() {
            true => p.raised,
            false => p.card,
        };
        let edge = Stroke::new(1.0, p.line);
        ui.painter()
            .rect(rect, radius, fill, edge, StrokeKind::Inside);
        let across = Layout::left_to_right(Align::Center);
        let inside = UiBuilder::new()
            .max_rect(rect.shrink2(INSIDE))
            .layout(across);
        contents(&mut ui.new_child(inside));
        super::focus_ring(ui, &response, theme::ROUND);
        match self.blocked {
            Some(reason) => response.on_hover_text(reason),
            None => response,
        }
    }
}
