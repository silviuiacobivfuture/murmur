//! The building blocks every view is made of.

mod area;
mod ask;
mod badge;
mod button;
mod card_row;
mod edits;
mod field;
pub mod marks;
mod menu;
mod offer;
mod refused;
mod row;
mod sections;
mod segments;
mod steps;
mod undo;
mod versions;
mod whose;

use eframe::egui::{
    self, Align, Color32, CornerRadius, FontId, Frame, Label, Layout, Margin, Rect, Response,
    RichText, Stroke, StrokeKind, Ui, Vec2,
};

use crate::{
    herdr::look,
    theme::{self, Palette, RADIUS, Tone},
};

pub use area::{column, lazily, rows, space_beside, to_edge};
pub use ask::{Answer, Ask, Asking, Change};
pub use badge::{badge, count, guest_badge, key_size, key_word, keys, takeover_badge};
pub use button::{Button, icon_button, icon_button_if};
#[cfg(test)]
pub(crate) use button::{HOVERED, INK_HOVERED, INK_PRESSED, PRESSED};
pub use card_row::CardRow;
pub use edits::{Checked, Edited, ValueRow};
pub use field::{Field, lines_field};
pub use menu::{Select, choice, entry_of_menu, menu};
pub use offer::{Area, Offer, check};
pub use refused::Refused;
pub use row::{PADDING, Row, row};
pub use sections::{Part, go_to, sections};
pub use segments::{segmented, segmented_wide};
pub use steps::{Step, Went, role_chips, role_choice, steps};
pub use undo::{Entry, Undo, Undone, action_menu};
pub use versions::{Chosen, Updating, Versioned, versions};
pub use whose::{agent_name, is_tight, machine_icon, place_mark};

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
    labelled_in(ui, theme::LABEL, name, about);
}

/// For names that are longer than "From".
pub fn labelled_in(ui: &mut Ui, width: f32, name: &str, about: impl FnOnce(&mut Ui)) {
    ui.horizontal_top(|ui| {
        let down = Layout::top_down(Align::Min);
        ui.allocate_ui_with_layout(Vec2::new(width, 18.0), down, |ui| {
            ui.set_width(width);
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
    ui.add(Label::new(look::lined(text.color(color))).wrap())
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

pub fn card<R>(ui: &mut Ui, contents: impl FnOnce(&mut Ui) -> R) -> R {
    let line = Palette::of(ui).line;
    card_in(ui, Stroke::new(1.0, line), contents)
}

/// A card that ends with a list, whose rows have room of their own.
pub fn card_of_rows<R>(ui: &mut Ui, contents: impl FnOnce(&mut Ui) -> R) -> R {
    let edge = Stroke::new(1.0, Palette::of(ui).line);
    with_edge(ui, edge, 8.0, contents)
}

/// A card with an edge of its own.
pub fn card_in<R>(ui: &mut Ui, edge: Stroke, contents: impl FnOnce(&mut Ui) -> R) -> R {
    with_edge(ui, edge, 0.0, contents)
}

/// `less` room below than at the other sides.
fn with_edge<R>(ui: &mut Ui, edge: Stroke, less: f32, contents: impl FnOnce(&mut Ui) -> R) -> R {
    let p = Palette::of(ui);
    // In a pane the cards are parts of it.
    let (edge, mut margin) = match look::is_on(ui) {
        true => (Stroke::NONE, Margin::symmetric(0, 8)),
        false if theme::is_small(ui) => (edge, Margin::same(14)),
        false => (edge, Margin::same(16)),
    };
    margin.bottom -= less as i8;
    Frame::new()
        .fill(p.card)
        .stroke(edge)
        .corner_radius(CornerRadius::same(theme::ROUND))
        .inner_margin(margin)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            contents(ui)
        })
        .inner
}

/// A box above a view, in the colour of what it is about.
pub fn notice<R>(ui: &mut Ui, color: Color32, contents: impl FnOnce(&mut Ui) -> R) -> R {
    let p = Palette::of(ui);
    let (fill, edge) = p.notice(color);
    // A takeover is asked for so seldom that it has to be told from the others.
    let edge = match color == p.takeover {
        true => Stroke::new(2.0, color),
        false => Stroke::new(1.0, edge),
    };
    let margin = match theme::is_small(ui) {
        true => Margin::symmetric(10, 8),
        false => Margin {
            left: 14,
            right: 12,
            top: 10,
            bottom: 10,
        },
    };
    Frame::new()
        .fill(fill)
        .stroke(edge)
        .corner_radius(CornerRadius::same(theme::ROUND))
        .inner_margin(margin)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 4.0;
            contents(ui)
        })
        .inner
}

/// Something that begins further to the right.
pub fn indented<R>(ui: &mut Ui, by: f32, contents: impl FnOnce(&mut Ui) -> R) -> R {
    let margin = Margin {
        left: by as i8,
        ..Margin::ZERO
    };
    Frame::new().inner_margin(margin).show(ui, contents).inner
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
        let above = if look::is_on(ui) { 0.0 } else { 0.18 };
        ui.add_space((ui.available_height() * above).clamp(12.0, 160.0));
        if !look::is_on(ui) {
            icon_in(ui, glyph, 36.0, Palette::of(ui).faint);
            ui.add_space(4.0);
        }
        heading(ui, title);
        let width = 440.0_f32.min(ui.available_width());
        ui.allocate_ui(Vec2::new(width, 0.0), |ui| note(ui, help));
    });
}

/// Shown until the first data arrives. Most things arrive before one could read
/// that they are awaited, so it waits a moment.
pub fn loading(ui: &mut Ui, what: &str) {
    const WAITS: f64 = 0.25;
    let (now, frame) = ui.input(|input| (input.time, f64::from(input.stable_dt)));
    let id = ui.scope_id().with(("loading", what));
    let (since, seen): (f64, f64) = ui.data(|data| data.get_temp(id)).unwrap_or((now, now));
    // It was gone in between, and is another wait now.
    let since = if now - seen > frame + 1.0 { now } else { since };
    ui.data_mut(|data| data.insert_temp(id, (since, now)));
    let shown = ((now - since - WAITS) / 0.12).clamp(0.0, 1.0) as f32;
    if shown < 1.0 {
        ui.set_opacity(shown);
        ui.ctx().request_repaint_after(match shown > 0.0 {
            true => std::time::Duration::ZERO,
            false => std::time::Duration::from_secs_f64((since + WAITS + 0.01 - now).max(0.0)),
        });
    }
    empty(
        ui,
        crate::icons::HOURGLASS,
        what,
        "This usually takes a moment.",
    );
}

/// Marks the widget the keyboard acts on.
pub fn focus_ring(ui: &Ui, response: &Response, radius: u8) {
    ring(ui, response, response.rect, radius);
}

/// The same around something that is filled, on which it would be lost.
fn ring_around(ui: &Ui, response: &Response, radius: u8) {
    ring(ui, response, response.rect.expand(4.0), radius + 4);
}

fn ring(ui: &Ui, response: &Response, rect: Rect, radius: u8) {
    if !response.has_focus() {
        return;
    }
    let stroke = Stroke::new(2.0, Palette::of(ui).accent);
    let radius = CornerRadius::same(radius);
    ui.painter()
        .rect_stroke(rect, radius, stroke, StrokeKind::Inside);
    if response.gained_focus() {
        response.scroll_to_me(None);
    }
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
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 4.0), egui::Sense::hover());
    let share = share.clamp(0.0, 1.0);
    response.widget_info(|| egui::WidgetInfo::new(egui::Role::ProgressIndicator));
    ui.painter()
        .rect_filled(rect, CornerRadius::same(2), p.raised);
    let mut filled = rect;
    filled.set_width(rect.width() * share);
    ui.painter()
        .rect_filled(filled, CornerRadius::same(2), p.tone(tone));
}

/// A frame around something to read.
pub fn well(ui: &Ui) -> Frame {
    framed(ui, Stroke::new(1.0, Palette::of(ui).line))
}

/// A frame around something to write in.
pub fn entry(ui: &Ui, focused: bool) -> Frame {
    entry_if(ui, focused, false)
}

/// The same, if what is written there may be refused.
fn entry_if(ui: &Ui, focused: bool, is_wrong: bool) -> Frame {
    let p = Palette::of(ui);
    let stroke = match (focused, is_wrong) {
        (true, false) => Stroke::new(2.0, p.accent),
        (true, true) => Stroke::new(2.0, p.bad),
        (false, true) => Stroke::new(1.0, p.bad),
        (false, false) => Stroke::new(1.0, p.border),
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
