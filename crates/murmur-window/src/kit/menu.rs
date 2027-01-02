use eframe::egui::{self, CornerRadius, Popup, Role, ScrollArea, Sense, Ui, Vec2, WidgetInfo};

use crate::{
    icons,
    kit::Button,
    theme::{self, CONTROL, Palette, RADIUS},
};

/// How wide the choices of every menu are, on windows that have the room.
const WIDTH: f32 = 342.0;

/// Goes first in a menu.
pub fn menu(ui: &mut Ui) {
    let space = ui.ctx().content_rect().width() - 32.0;
    ui.set_width(WIDTH.min(space));
    ui.spacing_mut().item_spacing.y = 0.0;
}

/// One choice of a menu, with what it means below. Returns whether it was
/// chosen.
pub fn choice(ui: &mut Ui, selected: bool, enabled: bool, name: &str, about: &str) -> bool {
    let glyph = selected.then_some(icons::CHECK);
    let role = Role::MenuItemRadio;
    entry(ui, role, selected, enabled, glyph, [name, about])
}

/// One line of a menu, with its icon, its name and what it means.
pub(super) fn entry(
    ui: &mut Ui,
    role: Role,
    selected: bool,
    enabled: bool,
    glyph: Option<&str>,
    [name, about]: [&str; 2],
) -> bool {
    let said = about;
    let p = Palette::of(ui);
    let width = ui.available_width();
    let left = 10.0 + theme::ICON + 8.0;
    let color = if enabled { p.text } else { p.faint };
    let painter = ui.painter();
    // A long name takes a second line, so that all of it can be read.
    let title = painter.layout(
        name.into(),
        theme::medium(theme::BODY),
        color,
        width - left - 10.0,
    );
    let small = theme::regular(theme::SMALL);
    let color = if enabled { p.soft } else { p.faint };
    let about = painter.layout(about.into(), small, color, width - left - 10.0);
    let padding = if theme::is_small(ui) { 10.0 } else { 7.0 };
    let height = title.size().y + about.size().y + 2.0 * padding;
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::focusable_noninteractive()
    };
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height.max(CONTROL)), sense);
    response.widget_info(|| match role {
        Role::MenuItemRadio => WidgetInfo::selected(role, enabled, selected, name),
        _ => WidgetInfo::labeled(role, enabled, name),
    });
    if !said.is_empty() {
        ui.ctx()
            .accesskit_node_builder(response.id, |node| node.set_description(said));
    }
    let fill = match (selected, enabled && response.hovered()) {
        (true, _) => p.selected,
        (false, true) => p.selected.gamma_multiply(0.65),
        (false, false) => egui::Color32::TRANSPARENT,
    };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(RADIUS), fill);
    let top = rect.top() + padding;
    if let Some(glyph) = glyph {
        painter.text(
            egui::pos2(rect.left() + 10.0, top + title.size().y / 2.0),
            egui::Align2::LEFT_CENTER,
            glyph,
            theme::icon(theme::ICON),
            if enabled { p.text } else { p.faint },
        );
    }
    let below = top + title.size().y;
    painter.galley(egui::pos2(rect.left() + left, top), title, p.text);
    painter.galley(egui::pos2(rect.left() + left, below), about, p.soft);
    super::focus_ring(ui, &response, RADIUS);
    // A click closes the menu by itself, a key or a screen reader does not.
    if response.clicked() {
        ui.close();
    }
    response.clicked()
}

/// A button that opens a list to choose from.
pub struct Select<'a> {
    pub id: &'a str,
    /// For screen readers, since all menus look alike.
    pub name: &'a str,
    pub word: &'a str,
    pub blocked: Option<&'a str>,
}

impl Select<'_> {
    /// Each option is a name and what it means. Returns the place of the one
    /// that was chosen.
    pub fn show(
        self,
        ui: &mut Ui,
        options: &[(String, String)],
        current: Option<usize>,
    ) -> Option<usize> {
        let button = Button::new(self.word).opens().named(self.name);
        let button = button.blocked(self.blocked);
        let open = ui.push_id(self.id, |ui| ui.add(button)).inner;
        let mut chosen = None;
        let tallest = ui.ctx().content_rect().height() * 0.6;
        Popup::menu(&open).show(|ui| {
            menu(ui);
            ScrollArea::vertical().max_height(tallest).show(ui, |ui| {
                for (index, (name, about)) in options.iter().enumerate() {
                    if choice(ui, current == Some(index), true, name, about) {
                        chosen = Some(index);
                    }
                }
            });
        });
        chosen.filter(|chosen| current != Some(*chosen))
    }
}
