//! The building blocks every view is made of.

mod button;
mod field;
mod menu;
mod offer;
mod row;

use eframe::egui::{
    self, Align, Color32, CornerRadius, FontId, Frame, Label, Layout, Margin, Response, RichText,
    ScrollArea, Stroke, StrokeKind, Ui, Vec2,
};

use crate::{
    herdr::look,
    theme::{self, Actor, Palette, RADIUS, Tone},
};

pub use button::{Button, icon_button, icon_button_if};
#[cfg(test)]
pub(crate) use button::{HOVERED, PRESSED};
pub use field::{Field, segmented};
pub use menu::{choice, menu};
pub use offer::{Area, Offer, Select};
pub use row::{Row, row};

pub fn text(ui: &mut Ui, text: impl Into<String>, font: FontId, tone: Option<Tone>) -> Response {
    let p = Palette::of(ui);
    text_in(ui, text, font, tone.map_or(p.text, |tone| p.tone(tone)))
}

pub fn text_in(ui: &mut Ui, text: impl Into<String>, font: FontId, color: Color32) -> Response {
    ui.add(Label::new(RichText::new(text).font(font).color(color)).truncate())
}

/// Secondary text on one line.
pub fn faint(ui: &mut Ui, text: impl Into<String>) -> Response {
    let color = Palette::of(ui).faint;
    ui.add(
        Label::new(
            RichText::new(text)
                .font(theme::regular(theme::SMALL))
                .color(color),
        )
        .truncate(),
    )
}

/// Secondary text that may take several lines.
pub fn details(ui: &mut Ui, text: impl Into<String>) -> Response {
    let color = Palette::of(ui).faint;
    let text = RichText::new(text).font(theme::regular(theme::SMALL));
    ui.add(Label::new(text.color(color)).wrap())
}

/// A short word in a column of its own, before what it is about.
pub fn label(ui: &mut Ui, name: &str) {
    ui.allocate_ui(Vec2::new(theme::LABEL, 18.0), |ui| {
        ui.set_width(theme::LABEL);
        faint(ui, name);
    });
}

/// The same with an explanation beside it, both on one baseline.
pub fn labelled(ui: &mut Ui, name: &str, about: impl FnOnce(&mut Ui)) {
    ui.horizontal_top(|ui| {
        let down = Layout::top_down(Align::Min);
        ui.allocate_ui_with_layout(Vec2::new(theme::LABEL, 18.0), down, |ui| {
            ui.set_width(theme::LABEL);
            // What its larger neighbour has above the baseline more than it.
            ui.add_space((theme::BODY - theme::SMALL).floor());
            faint(ui, name);
        });
        about(ui);
    });
}

/// An explanation that may take several lines.
pub fn note(ui: &mut Ui, text: impl Into<String>) -> Response {
    let color = Palette::of(ui).soft;
    let text = RichText::new(text).font(theme::regular(theme::BODY));
    ui.add(Label::new(look::lined(ui, text.color(color))).wrap())
}

pub fn heading(ui: &mut Ui, title: &str) -> Response {
    text(ui, title, theme::bold(theme::HEADING), None)
}

pub fn icon(ui: &mut Ui, glyph: &str, size: f32, tone: Tone) -> Response {
    icon_in(ui, glyph, size, Palette::of(ui).tone(tone))
}

pub fn icon_in(ui: &mut Ui, glyph: &str, size: f32, color: Color32) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        glyph,
        theme::icon(size),
        color,
    );
    response
}

/// An icon and a word, so that a state never depends on its colour.
pub fn badge(ui: &mut Ui, glyph: &str, word: &str, tone: Tone) -> Response {
    let p = Palette::of(ui);
    badge_in(ui, glyph, word, p.tone(tone), p.wash(tone))
}

/// Says whose something is, in the colour of other Humans.
pub fn guest_badge(ui: &mut Ui, name: &str) -> Response {
    let p = Palette::of(ui);
    let color = p.actor(Actor::Guest);
    badge_in(ui, crate::icons::USER, name, color, p.tint(color))
}

/// The same in any colour.
pub fn badge_in(ui: &mut Ui, glyph: &str, word: &str, color: Color32, fill: Color32) -> Response {
    let painter = ui.painter();
    let icon = painter.layout_no_wrap(glyph.into(), theme::icon(theme::ICON_SMALL), color);
    let word = painter.layout_no_wrap(word.into(), theme::medium(theme::SMALL), color);
    let gap = if word.is_empty() { 0.0 } else { 5.0 };
    let size = Vec2::new(icon.size().x + word.size().x + gap + 14.0, 22.0);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::hover());
    let name = word.text().to_owned();
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &name));
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(6), fill);
    let middle = |height: f32| rect.center().y - height / 2.0;
    let left = rect.left() + 7.0;
    let word_left = left + icon.size().x + gap;
    painter.galley(egui::pos2(left, middle(icon.size().y)), icon, color);
    painter.galley(egui::pos2(word_left, middle(word.size().y)), word, color);
    response
}

pub fn card<R>(ui: &mut Ui, contents: impl FnOnce(&mut Ui) -> R) -> R {
    let line = Palette::of(ui).line;
    card_in(ui, Stroke::new(1.0, line), contents)
}

/// A card with an edge of its own.
pub fn card_in<R>(ui: &mut Ui, edge: Stroke, contents: impl FnOnce(&mut Ui) -> R) -> R {
    let p = Palette::of(ui);
    // In a pane the cards are parts of it.
    let (edge, margin) = match look::is_on(ui) {
        true => (Stroke::NONE, Margin::symmetric(0, 8)),
        false => (edge, Margin::same(14)),
    };
    Frame::new()
        .fill(p.card)
        .stroke(edge)
        .corner_radius(CornerRadius::same(10))
        .inner_margin(margin)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            contents(ui)
        })
        .inner
}

/// A line across the current width.
pub fn divider(ui: &mut Ui) {
    let line = Palette::of(ui).line;
    let (rect, _) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, 0.0, line);
}

/// What an empty list says: what belongs here and how to get it.
pub fn empty(ui: &mut Ui, glyph: &str, title: &str, help: &str) {
    ui.vertical_centered(|ui| {
        let above = if look::is_on(ui) { 0.0 } else { 0.22 };
        ui.add_space((ui.available_height() * above).clamp(12.0, 140.0));
        if !look::is_on(ui) {
            icon(ui, glyph, 36.0, Tone::Plain);
        }
        ui.add_space(4.0);
        heading(ui, title);
        let width = 420.0_f32.min(ui.available_width());
        ui.allocate_ui(Vec2::new(width, 0.0), |ui| note(ui, help));
    });
}

/// Shown until the first data arrives.
pub fn loading(ui: &mut Ui, what: &str) {
    empty(
        ui,
        crate::icons::HOURGLASS,
        what,
        "This usually takes a moment.",
    );
}

/// Marks the widget the keyboard acts on.
pub fn focus_ring(ui: &Ui, response: &Response, radius: u8) {
    if response.has_focus() {
        let accent = Palette::of(ui).accent;
        ui.painter().rect_stroke(
            response.rect,
            CornerRadius::same(radius),
            Stroke::new(2.0, accent),
            StrokeKind::Inside,
        );
        if response.gained_focus() {
            response.scroll_to_me(None);
        }
    }
}

/// A scrolling column that fills the rest of the view, with the content kept
/// clear of the scroll bar and to a readable width.
pub fn column<R>(ui: &mut Ui, id: &str, widest: f32, contents: impl FnOnce(&mut Ui) -> R) -> R {
    ScrollArea::vertical()
        .id_salt(id)
        .auto_shrink(false)
        .show(ui, |ui| {
            let width = (ui.available_width() - 6.0).min(widest);
            ui.allocate_ui_with_layout(Vec2::new(width, 0.0), Layout::top_down(Align::Min), |ui| {
                ui.set_width(width);
                let result = contents(ui);
                ui.add_space(theme::GAP);
                result
            })
            .inner
        })
        .inner
}

/// A line of a known height. egui aligns widgets only to those before them, so
/// a small icon followed by a taller button would otherwise sit too high.
pub fn line<R>(ui: &mut Ui, height: f32, contents: impl FnOnce(&mut Ui) -> R) -> R {
    ui.horizontal(|ui| {
        ui.set_height(height);
        contents(ui)
    })
    .inner
}

/// A line of buttons and fields.
pub fn controls<R>(ui: &mut Ui, contents: impl FnOnce(&mut Ui) -> R) -> R {
    let height = theme::control(ui);
    line(ui, height, contents)
}

/// A line of small buttons.
pub fn small_controls<R>(ui: &mut Ui, contents: impl FnOnce(&mut Ui) -> R) -> R {
    let height = theme::pressable(ui, 28.0);
    line(ui, height, contents)
}

/// Places contents at the right end of the current line, first item outermost.
pub fn right<R>(ui: &mut Ui, contents: impl FnOnce(&mut Ui) -> R) -> R {
    ui.with_layout(Layout::right_to_left(Align::Center), contents)
        .inner
}

/// How far something is, with the amount as text beside it by the caller.
pub fn progress(ui: &mut Ui, share: f32, tone: Tone) {
    let p = Palette::of(ui);
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 6.0), egui::Sense::hover());
    let share = share.clamp(0.0, 1.0);
    response.widget_info(|| egui::WidgetInfo::new(egui::Role::ProgressIndicator));
    ui.painter()
        .rect_filled(rect, CornerRadius::same(3), p.raised);
    let mut filled = rect;
    filled.set_width(rect.width() * share);
    ui.painter()
        .rect_filled(filled, CornerRadius::same(3), p.tone(tone));
}

/// A frame around something to read.
pub fn well(ui: &Ui) -> Frame {
    framed(ui, Stroke::new(1.0, Palette::of(ui).line))
}

/// A frame around something to write in.
pub fn entry(ui: &Ui, focused: bool) -> Frame {
    let p = Palette::of(ui);
    let stroke = if focused {
        Stroke::new(2.0, p.accent)
    } else {
        Stroke::new(1.0, p.border)
    };
    framed(ui, stroke)
}

fn framed(ui: &Ui, stroke: Stroke) -> Frame {
    let p = Palette::of(ui);
    Frame::new()
        .fill(p.page)
        .stroke(stroke)
        .corner_radius(CornerRadius::same(RADIUS))
}
