use eframe::egui::{Frame, Id, Margin, Response, RichText, Role, TextEdit, Ui, WidgetInfo};

use crate::theme::{self, Palette, Tone};

/// A one-line text field.
pub struct Field<'a> {
    id: Id,
    hint: &'a str,
    glyph: Option<&'a str>,
    secret: bool,
    name: Option<&'a str>,
    is_wrong: bool,
}

impl<'a> Field<'a> {
    /// The hint also names the field for screen readers, unless `named` does.
    pub fn new(id: impl std::hash::Hash + std::fmt::Debug, hint: &'a str) -> Self {
        Self {
            id: Id::unique(("field", id)),
            hint,
            glyph: None,
            secret: false,
            name: None,
            is_wrong: false,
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

    pub fn named(mut self, name: &'a str) -> Self {
        self.name = Some(name);
        self
    }

    /// What it holds is refused, which the caller explains below it.
    pub fn wrong(mut self, is_wrong: bool) -> Self {
        self.is_wrong = is_wrong;
        self
    }

    pub fn show(self, ui: &mut Ui, text: &mut String) -> Response {
        let focused = ui.memory(|memory| memory.has_focus(self.id));
        let width = ui.available_width();
        let faint = Palette::of(ui).faint;
        let height = theme::pressable(ui, 40.0);
        super::entry_if(ui, focused, self.is_wrong)
            .inner_margin(Margin::symmetric(14, 0))
            .show(ui, |ui| {
                ui.set_width(width - 28.0);
                ui.set_height(height);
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
                            .font(theme::regular(theme::written(ui))),
                    );
                    let name = self.name.unwrap_or(self.hint);
                    response.widget_info(|| WidgetInfo::labeled(Role::TextInput, true, name));
                    if response.gained_focus() {
                        response.scroll_to_me(None);
                    }
                    response
                })
                .inner
            })
            .inner
    }
}

/// A field of several lines. Its name is for screen readers.
pub fn lines_field(ui: &mut Ui, id: Id, name: &str, typed: &mut String, rows: usize) -> Response {
    let focused = ui.memory(|memory| memory.has_focus(id));
    let field = super::entry(ui, focused)
        .inner_margin(Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.add(
                TextEdit::multiline(typed)
                    .id(id)
                    .frame(Frame::NONE)
                    .margin(Margin::ZERO)
                    .font(theme::regular(theme::written(ui)))
                    .desired_width(f32::INFINITY)
                    .desired_rows(rows),
            )
        })
        .inner;
    field.widget_info(|| WidgetInfo::labeled(Role::MultilineTextInput, true, name));
    if field.gained_focus() {
        field.scroll_to_me(None);
    }
    field
}
