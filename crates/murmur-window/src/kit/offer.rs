use eframe::egui::{
    self, Color32, CornerRadius, Frame, Id, Key, KeyboardShortcut, Margin, Modifiers, Rect,
    Response, RichText, Role, Sense, Stroke, StrokeKind, TextEdit, Ui, Vec2, WidgetInfo,
};

use crate::{
    icons,
    theme::{self, Palette, RADIUS},
};

/// How wide a mark is.
const MARK: f32 = 16.0;
/// How far its surface goes beyond the text above and below it.
const BLEED: f32 = 8.0;

/// One answer to pick, with what it means below. All of it can be pressed.
pub struct Offer<'a> {
    /// Whether others can be picked as well.
    pub several: bool,
    pub chosen: bool,
    pub enabled: bool,
    pub label: &'a str,
    pub about: &'a str,
    /// The key that chooses it, as a reminder at the right.
    pub key: Option<&'a str>,
}

fn focused() -> Id {
    Id::unique("offer with the focus")
}

/// Whether an answer to pick has the focus.
pub fn is_on_offer(ctx: &egui::Context) -> bool {
    let offer = ctx.data(|data| data.get_temp::<Id>(focused()));
    offer.is_some() && offer == ctx.memory(|memory| memory.focused())
}

impl Offer<'_> {
    pub fn show(self, ui: &mut Ui) -> Response {
        let p = Palette::of(ui);
        let width = ui.available_width();
        let (left, padding) = (MARK + 10.0, 10.0);
        let color = if self.enabled { p.text } else { p.faint };
        let painter = ui.painter();
        let end = if self.key.is_some() { 30.0 } else { 0.0 };
        let space = width - left - end;
        let label = painter.layout(self.label.into(), theme::medium(theme::BODY), color, space);
        let soft = if self.enabled { p.soft } else { p.faint };
        let about = (!self.about.is_empty())
            .then(|| painter.layout(self.about.into(), theme::regular(theme::BODY), soft, space));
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
        let fill = match self.chosen {
            true if super::fill_below(ui) == p.raised => p.selected,
            true => p.raised,
            false => super::button::raised(ui).gamma_multiply(match self.enabled {
                true => super::button::warmth(ui, &response),
                false => 0.0,
            }),
        };
        let painter = ui.painter();
        let surface = rect.expand2(Vec2::new(BLEED, 0.0));
        painter.rect_filled(surface, CornerRadius::same(RADIUS), fill);
        let top = rect.top() + (height - text.max(MARK)) / 2.0;
        self.mark(ui, egui::pos2(rect.left(), top + 1.0));
        let label_height = label.size().y;
        let below = top + label_height;
        painter.galley(egui::pos2(rect.left() + left, top), label, color);
        if let Some(about) = about {
            painter.galley(egui::pos2(rect.left() + left, below), about, soft);
        }
        if let Some(key) = self.key {
            let at = egui::pos2(rect.right() - 20.0, top + label_height / 2.0);
            super::key_word(ui, at, key, p.faint);
        }
        if response.has_focus() {
            ui.data_mut(|data| data.insert_temp(focused(), response.id));
        }
        super::focus_ring(ui, &response.clone().with_new_rect(surface), RADIUS);
        response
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
    /// Whether Enter goes on, and only Shift+Enter makes a new line.
    pub goes_on: bool,
}

/// Whether Enter was pressed in a field that `goes_on`.
pub fn is_entered(ui: &Ui, response: &Response) -> bool {
    let is_it = |input: &egui::InputState| {
        input.key_pressed(Key::Enter) && !input.modifiers.shift && !input.modifiers.command
    };
    response.has_focus() && ui.input(is_it)
}

impl Area<'_> {
    /// Gives it the focus when it is shown next. A click on something else, such
    /// as the button that opens it, would take the focus away again.
    pub fn focus(ui: &Ui, id: Id) {
        Self::focus_in(ui.ctx(), id);
    }

    /// The same where nothing is drawn.
    pub fn focus_in(ctx: &egui::Context, id: Id) {
        ctx.data_mut(|data| data.insert_temp(Id::unique("focus area"), id));
    }

    pub fn show(self, ui: &mut Ui, text: &mut String) -> Response {
        let focused = ui.memory(|memory| memory.has_focus(self.id));
        let faint = Palette::of(ui).faint;
        let line = match self.goes_on {
            true => Modifiers::SHIFT,
            false => Modifiers::NONE,
        };
        super::entry(ui, focused)
            .inner_margin(Margin::symmetric(12, 8))
            .show(ui, |ui| {
                let edit = TextEdit::multiline(text)
                    .id(self.id)
                    .frame(Frame::NONE)
                    .margin(Margin::ZERO)
                    .hint_text(RichText::new(self.hint).color(faint))
                    .font(theme::regular(theme::written(ui)))
                    .desired_width(f32::INFINITY)
                    .desired_rows(2)
                    .return_key(KeyboardShortcut::new(line, Key::Enter))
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

/// One thing that is on or off, with what it means at its right.
pub fn check(ui: &mut Ui, on: &mut bool, label: &str) -> Response {
    check_named(ui, on, label, label)
}

/// The same, where `name` says to screen readers what the short label is about.
pub fn check_named(ui: &mut Ui, on: &mut bool, label: &str, name: &str) -> Response {
    const BOX: f32 = 15.0;
    let p = Palette::of(ui);
    let color = Color32::PLACEHOLDER;
    let painter = ui.painter();
    let small = theme::regular(theme::SMALL);
    let space = ui.available_width();
    let word = painter.layout(label.into(), small, color, space - BOX - 8.0);
    let size = Vec2::new(
        (BOX + 8.0 + word.size().x).min(space),
        theme::pressable(ui, 32.0).max(word.size().y),
    );
    let (rect, mut response) = ui.allocate_exact_size(size, Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let is_on = *on;
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, is_on, name));
    let middle = rect.left_center() + Vec2::new(BOX / 2.0, 0.0);
    let place = Rect::from_center_size(middle, Vec2::splat(BOX));
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    let round = CornerRadius::same(3);
    if is_on {
        painter.rect_filled(place, round, p.accent);
        let mark = theme::icon(12.0);
        let center = egui::Align2::CENTER_CENTER;
        painter.text(
            place.center(),
            center,
            crate::icons::CHECK,
            mark,
            p.on_accent,
        );
    } else {
        let edge = Stroke::new(1.0, p.border);
        painter.rect_stroke(place, round, edge, StrokeKind::Inside);
    }
    let top = rect.center().y - word.size().y / 2.0;
    painter.galley(egui::pos2(place.right() + 8.0, top), word, p.text);
    super::focus_ring(ui, &response, 4);
    response
}
