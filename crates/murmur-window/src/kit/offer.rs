use eframe::egui::{
    self, ComboBox, CornerRadius, Frame, Id, Margin, Response, RichText, Role, Sense, Stroke,
    StrokeKind, TextEdit, Ui, Vec2, WidgetInfo,
};

use crate::{
    icons,
    theme::{self, Palette, RADIUS},
};

/// How wide a mark is.
const MARK: f32 = 17.0;

/// One answer to pick, with what it means below. All of it can be pressed.
pub struct Offer<'a> {
    /// Whether others can be picked as well.
    pub several: bool,
    pub chosen: bool,
    pub enabled: bool,
    pub label: &'a str,
    pub about: &'a str,
}

impl Offer<'_> {
    /// Returns whether it was pressed.
    pub fn show(self, ui: &mut Ui) -> bool {
        let p = Palette::of(ui);
        let width = ui.available_width();
        let (left, padding) = (
            10.0 + MARK + 10.0,
            if theme::is_small(ui) { 12.0 } else { 8.0 },
        );
        let color = if self.enabled { p.text } else { p.faint };
        let painter = ui.painter();
        let room = width - left - 10.0;
        let label = painter.layout(self.label.into(), theme::medium(theme::BODY), color, room);
        let soft = if self.enabled { p.soft } else { p.faint };
        let about = (!self.about.is_empty())
            .then(|| painter.layout(self.about.into(), theme::regular(theme::BODY), soft, room));
        let text = label.size().y + about.as_ref().map_or(0.0, |about| about.size().y);
        let height = theme::pressable(ui, text.max(MARK) + 2.0 * padding);
        let sense = if self.enabled {
            Sense::click()
        } else {
            Sense::hover()
        };
        let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), sense);
        let role = if self.several {
            Role::CheckBox
        } else {
            Role::RadioButton
        };
        response.widget_info(|| WidgetInfo::selected(role, self.enabled, self.chosen, self.label));
        if !self.about.is_empty() {
            ui.ctx().accesskit_node_builder(response.id, |node| {
                node.set_description(self.about);
            });
        }
        let (fill, line) = match (self.chosen, self.enabled && response.hovered()) {
            (true, _) => (p.selected, p.accent),
            (false, true) => (p.raised, p.border),
            (false, false) => (p.card, p.border),
        };
        let stroke = Stroke::new(1.0, line);
        let painter = ui.painter();
        painter.rect(
            rect,
            CornerRadius::same(RADIUS),
            fill,
            stroke,
            StrokeKind::Inside,
        );
        let top = rect.top() + (height - text.max(MARK)) / 2.0;
        self.mark(ui, rect.left_top() + Vec2::new(10.0, top - rect.top()));
        let below = top + label.size().y;
        painter.galley(egui::pos2(rect.left() + left, top), label, color);
        if let Some(about) = about {
            painter.galley(egui::pos2(rect.left() + left, below), about, soft);
        }
        super::focus_ring(ui, &response, RADIUS);
        response.clicked()
    }

    /// Round if only one can be picked, as everywhere.
    fn mark(&self, ui: &Ui, at: egui::Pos2) {
        let p = Palette::of(ui);
        let color = if self.enabled { p.accent } else { p.faint };
        let rect = egui::Rect::from_min_size(at, Vec2::splat(MARK));
        let painter = ui.painter();
        let radius = MARK / 2.0;
        match (self.several, self.chosen) {
            (false, true) => {
                painter.circle(rect.center(), radius - 1.0, p.page, Stroke::new(2.0, color));
                painter.circle_filled(rect.center(), 4.5, color);
            }
            (false, false) => {
                painter.circle(
                    rect.center(),
                    radius - 0.5,
                    p.raised,
                    Stroke::new(1.0, p.border),
                );
            }
            (true, true) => {
                painter.rect_filled(rect, CornerRadius::same(4), color);
                painter.text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    icons::CHECK,
                    theme::icon(theme::ICON_SMALL),
                    p.on_accent,
                );
            }
            (true, false) => {
                let stroke = Stroke::new(1.0, p.border);
                let radius = CornerRadius::same(4);
                painter.rect(rect, radius, p.raised, stroke, StrokeKind::Inside);
            }
        }
    }
}

/// A field for several lines that grows with its text.
pub struct Area<'a> {
    pub id: Id,
    pub hint: &'a str,
    /// For screen readers.
    pub name: &'a str,
    pub enabled: bool,
    /// The longest text, in characters.
    pub limit: usize,
}

impl Area<'_> {
    /// Gives it the focus when it is shown next. A click on something else, such
    /// as the button that opens it, would take the focus away again.
    pub fn focus(ui: &Ui, id: Id) {
        ui.data_mut(|data| data.insert_temp(Id::unique("focus area"), id));
    }

    pub fn show(self, ui: &mut Ui, text: &mut String) -> Response {
        let focused = ui.memory(|memory| memory.has_focus(self.id));
        let faint = Palette::of(ui).faint;
        super::entry(ui, focused)
            .inner_margin(Margin::symmetric(10, 8))
            .show(ui, |ui| {
                let edit = TextEdit::multiline(text)
                    .id(self.id)
                    .frame(Frame::NONE)
                    .margin(Margin::ZERO)
                    .hint_text(RichText::new(self.hint).color(faint))
                    .font(theme::regular(theme::BODY))
                    .desired_width(f32::INFINITY)
                    .desired_rows(2)
                    .char_limit(self.limit)
                    .interactive(self.enabled);
                let response = ui.add(edit);
                let wanted = Id::unique("focus area");
                if ui.data(|data| data.get_temp(wanted)) == Some(self.id) {
                    ui.data_mut(|data| data.remove::<Id>(wanted));
                    response.request_focus();
                }
                response.widget_info(|| {
                    WidgetInfo::labeled(Role::MultilineTextInput, self.enabled, self.name)
                });
                response
            })
            .inner
    }
}

/// A button that opens a list to choose from.
pub struct Select<'a> {
    pub id: &'a str,
    /// For screen readers, since all menus look alike.
    pub name: &'a str,
    pub word: &'a str,
    pub width: f32,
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
        let mut chosen = None;
        let enabled = self.blocked.is_none();
        ui.add_enabled_ui(enabled, |ui| {
            ui.spacing_mut().interact_size.y = theme::control(ui);
            let tallest = ui.ctx().content_rect().height() * 0.6;
            let shown = ComboBox::from_id_salt(self.id)
                .width(self.width)
                .height(tallest)
                .truncate()
                .selected_text(self.word)
                .show_ui(ui, |ui| {
                    super::menu(ui);
                    for (index, (name, about)) in options.iter().enumerate() {
                        let is_current = current == Some(index);
                        if super::choice(ui, is_current, true, name, about) {
                            chosen = Some(index);
                        }
                    }
                });
            shown
                .response
                .widget_info(|| WidgetInfo::labeled(Role::ComboBox, enabled, self.name));
            super::focus_ring(ui, &shown.response, RADIUS);
            if let Some(reason) = self.blocked {
                shown.response.on_disabled_hover_text(reason);
            }
        });
        chosen.filter(|chosen| current != Some(*chosen))
    }
}
