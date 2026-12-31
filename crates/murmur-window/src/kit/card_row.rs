//! Something of several lines that opens as a whole.

use eframe::egui::{
    Align, CornerRadius, Id, Layout, Response, Role, Sense, Ui, UiBuilder, Vec2, WidgetInfo,
};

use crate::theme;

/// Around the contents. It goes beyond them at the sides, which line up with the
/// text around it.
const INSIDE: Vec2 = Vec2::new(8.0, 10.0);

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
        let rect = rect.expand2(Vec2::new(INSIDE.x, 0.0));
        let enabled = self.blocked.is_none();
        let sense = match enabled {
            true => Sense::click(),
            false => Sense::focusable_noninteractive(),
        };
        let response = ui.interact(rect, self.id, sense);
        response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, self.name));
        super::marks::note(ui, self.id, rect, false);
        let share = match enabled {
            true => super::button::warmth(ui, &response),
            false => 0.0,
        };
        let fill = super::button::raised(ui).gamma_multiply(share);
        ui.painter()
            .rect_filled(rect, CornerRadius::same(theme::RADIUS), fill);
        let across = Layout::left_to_right(Align::Center);
        let inside = UiBuilder::new()
            .max_rect(rect.shrink2(INSIDE))
            .layout(across);
        contents(&mut ui.new_child(inside));
        super::focus_ring(ui, &response, theme::RADIUS);
        match self.blocked {
            Some(reason) => super::tip(response, reason),
            None => response,
        }
    }
}
