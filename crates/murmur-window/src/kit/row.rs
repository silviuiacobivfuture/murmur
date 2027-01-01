use eframe::egui::{
    Align, CornerRadius, Id, Layout, Response, Role, Sense, Ui, UiBuilder, Vec2, WidgetInfo,
};

use crate::{
    icons,
    theme::{self, Palette, RADIUS},
};

/// Between the edge of a row and its contents.
pub const PADDING: f32 = 8.0;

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
    drawn(ui, row, Sense::click(), contents)
}

/// The same in a long list, which is one stop of the Tab key: the arrows go from one to
/// the next, and `is_stop` tells where they are.
pub fn row_of_many(
    ui: &mut Ui,
    row: &Row<'_>,
    is_stop: bool,
    contents: impl FnOnce(&mut Ui),
) -> Response {
    let is_stop = is_stop || ui.memory(|memory| memory.has_focus(row.id));
    let sense = if is_stop {
        Sense::click()
    } else {
        Sense::CLICK
    };
    drawn(ui, row, sense, contents)
}

fn drawn(ui: &mut Ui, row: &Row<'_>, sense: Sense, contents: impl FnOnce(&mut Ui)) -> Response {
    let (_, rect) = ui.allocate_space(Vec2::new(ui.available_width(), row.height));
    let rect = rect.expand2(Vec2::new(row.bleed, 0.0));
    let response = ui.interact(rect, row.id, sense);
    response.widget_info(|| WidgetInfo::selected(Role::ListItem, true, row.selected, row.name));
    super::marks::note(ui, row.id, rect, row.selected);
    if !ui.is_rect_visible(rect) {
        super::focus_ring(ui, &response, RADIUS);
        return response;
    }
    let p = Palette::of(ui);
    let radius = CornerRadius::same(RADIUS);
    let fill = match (row.selected, super::button::warmth(ui, &response)) {
        (true, _) => p.selected,
        (false, share) => super::button::raised(ui).gamma_multiply(share),
    };
    ui.painter().rect_filled(rect, radius, fill);
    let inner = rect.shrink2(Vec2::new(PADDING, 0.0));
    let mut child = ui.new_child(
        UiBuilder::new()
            .id_salt(row.id)
            .max_rect(inner)
            .layout(Layout::left_to_right(Align::Center)),
    );
    child.spacing_mut().item_spacing.x = 12.0;
    child.shrink_clip_rect(rect);
    contents(&mut child);
    super::focus_ring(ui, &response, RADIUS);
    response
}

/// Says at the right end of a row that it leads somewhere.
pub fn leads(ui: &mut Ui) {
    super::icon_in(ui, icons::CARET_RIGHT, theme::ICON, Palette::of(ui).faint);
}
