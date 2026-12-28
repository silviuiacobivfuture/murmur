use eframe::egui::{
    self, CornerRadius, Frame, Id, Margin, Response, RichText, Role, Sense, Stroke, StrokeKind,
    TextEdit, Ui, Vec2, WidgetInfo,
};

use crate::theme::{self, Palette, RADIUS, Tone};

/// A one-line text field.
pub struct Field<'a> {
    id: Id,
    hint: &'a str,
    glyph: Option<&'a str>,
    secret: bool,
}

impl<'a> Field<'a> {
    /// The hint also names the field for screen readers.
    pub fn new(id: impl std::hash::Hash + std::fmt::Debug, hint: &'a str) -> Self {
        Self {
            id: Id::unique(("field", id)),
            hint,
            glyph: None,
            secret: false,
        }
    }

    pub fn icon(mut self, glyph: &'a str) -> Self {
        self.glyph = Some(glyph);
        self
    }

    /// Shows dots instead of the text.
    pub fn secret(mut self) -> Self {
        self.secret = true;
        self
    }

    pub fn show(self, ui: &mut Ui, text: &mut String) -> Response {
        let focused = ui.memory(|memory| memory.has_focus(self.id));
        let width = ui.available_width();
        let faint = Palette::of(ui).faint;
        let height = theme::control(ui);
        super::entry(ui, focused)
            .inner_margin(Margin::symmetric(10, 0))
            .show(ui, |ui| {
                ui.set_width(width - 22.0);
                ui.set_height(height - 2.0);
                ui.horizontal_centered(|ui| {
                    if let Some(glyph) = self.glyph {
                        super::icon(ui, glyph, theme::ICON, Tone::Plain);
                    }
                    // The text would be at the top of anything higher than itself.
                    ui.spacing_mut().interact_size.y = 0.0;
                    let response = ui.add(
                        TextEdit::singleline(text)
                            .id(self.id)
                            .password(self.secret)
                            .frame(Frame::NONE)
                            .margin(Margin::ZERO)
                            .hint_text(RichText::new(self.hint).color(faint))
                            .desired_width(ui.available_width())
                            .font(theme::regular(theme::BODY)),
                    );
                    let name = self.hint;
                    response.widget_info(|| WidgetInfo::labeled(Role::TextInput, true, name));
                    response
                })
                .inner
            })
            .inner
    }
}

/// One choice out of a few, all visible. Returns the choice that was clicked.
pub fn segmented<T: Copy + PartialEq>(
    ui: &mut Ui,
    options: &[(T, &str, &str)],
    current: Option<T>,
) -> Option<T> {
    let p = Palette::of(ui);
    let mut chosen = None;
    // The first line starts out as high as its buttons, so that a label before
    // it stays level with them.
    let height = theme::control(ui);
    ui.spacing_mut().interact_size.y = height;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(4.0);
        for &(value, glyph, name) in options {
            let selected = current == Some(value);
            let color = if selected { p.text } else { p.soft };
            // The mark shows the choice without relying on its colour.
            let mark = if selected { crate::icons::CHECK } else { glyph };
            let icon = ui
                .painter()
                .layout_no_wrap(mark.into(), theme::icon(theme::ICON), color);
            let word = ui
                .painter()
                .layout_no_wrap(name.into(), theme::medium(theme::BODY), color);
            let width = icon.size().x + word.size().x + 29.0;
            let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
            response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, selected, name));
            let (fill, line) = match (selected, response.hovered()) {
                (true, _) => (p.selected, p.accent),
                (false, true) => (p.raised, p.border),
                (false, false) => (p.card, p.border),
            };
            ui.painter().rect(
                rect,
                CornerRadius::same(RADIUS),
                fill,
                Stroke::new(1.0, line),
                StrokeKind::Inside,
            );
            let middle = |height: f32| rect.center().y - height / 2.0;
            let left = rect.left() + 11.0;
            let word_left = left + icon.size().x + 7.0;
            ui.painter()
                .galley(egui::pos2(left, middle(icon.size().y)), icon, color);
            ui.painter()
                .galley(egui::pos2(word_left, middle(word.size().y)), word, color);
            super::focus_ring(ui, &response, RADIUS);
            if response.clicked() && !selected {
                chosen = Some(value);
            }
        }
    });
    chosen
}
