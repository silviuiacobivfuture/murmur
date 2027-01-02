//! The building blocks every view is made of.

mod area;
mod ask;
mod badge;
mod button;
mod card_row;
mod diff;
mod edits;
mod empty;
mod facts;
mod field;
mod foot;
mod holds;
mod looks;
mod marked;
pub mod marks;
mod menu;
mod offer;
mod refused;
mod row;
mod sections;
mod segments;
mod steps;
mod switch;
mod tabs;
mod tall;
mod tip;
mod undo;
mod versions;
mod whose;

use eframe::egui::{
    self, Align, Color32, CornerRadius, FontId, Frame, Label, Layout, Margin, Rect, Response,
    RichText, Stroke, StrokeKind, Ui, UiBuilder, UiStackInfo, Vec2,
};

use crate::{
    herdr::look,
    theme::{self, Palette, Tone},
};

pub use area::{column, rows, space_beside, to_edge, uneven};
pub use ask::{Answer, Ask, Asking, Change, command};
pub use badge::{
    badge, badge_width, count, guest_badge, key_size, key_word, keys, keys_width, lead_badge,
};
pub(crate) use button::warmth;
pub use button::{Button, icon_button, icon_button_if};
#[cfg(test)]
pub(crate) use button::{INK_HOVERED, INK_PRESSED};
pub use card_row::CardRow;
pub use diff::{Line, changed, compare, diff, folded};
pub use edits::{Checked, Edited, ValueRow, edit, focus_checked, is_edited};
pub use empty::empty;
pub use facts::{Fact, facts, facts_width};
pub use field::{Field, lines_field};
pub use foot::{above_foot, foot};
pub use holds::{held, several};
pub use looks::{owner_mark, who_bar, who_ground, who_icon, who_mark, who_name, who_ring};
pub use menu::{Select, choice, menu};
pub use offer::{Area, Offer, check, check_named, is_entered, is_on_offer};
pub use refused::Refused;
pub use row::{PADDING, Row, leads, row, row_of_many};
pub use sections::{Part, go_to, sections};
pub use segments::segmented;
pub use steps::{Step, Went, role_chips, role_choice, steps};
pub use switch::switch;
pub use tabs::{part, tabs};
pub use tall::{Tall, sign, small, tall_row, two_lines};
pub use tip::tip;
pub use undo::{Entry, Undo, Undone, action_menu, actions, actions_at};
pub use versions::{Chosen, Updating, Versioned, versions};
pub use whose::{agent_name, cut, is_tight, machine_icon, place_mark};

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
    let text = marked::marked(ui, &text.into(), theme::SMALL, None);
    ui.add(Label::new(text).wrap())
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
    let text = marked::marked(ui, &text.into(), theme::BODY, Some(look::LINE));
    ui.add(Label::new(text).wrap())
}

/// A sentence that matters as much as what is around it.
pub fn sentence(ui: &mut Ui, text: &str) -> Response {
    let color = Palette::of(ui).text;
    let size = (theme::BODY, color);
    let text = marked::colored(ui, text, size, Some(look::LINE));
    ui.add(Label::new(text).wrap())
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

/// What belongs together, without a frame: the space after it keeps it apart from
/// the rest.
pub fn block<R>(ui: &mut Ui, contents: impl FnOnce(&mut Ui) -> R) -> R {
    // In a pane they are parts of it, one close below the other.
    let (above, below) = match look::is_on(ui) {
        true => (8.0, 8.0),
        // A surface has its own space around it.
        false if fill_below(ui) == Palette::of(ui).card => (0.0, 0.0),
        false => (0.0, 12.0),
    };
    ui.vertical(|ui| {
        ui.set_width(ui.available_width());
        ui.add_space(above);
        let result = contents(ui);
        // Even no space at all would count as one more thing.
        if below > 0.0 {
            ui.add_space(below);
        }
        result
    })
    .inner
}

/// A group with a heading, and at its right a word that does something.
pub fn section<R>(
    ui: &mut Ui,
    title: &str,
    action: impl FnOnce(&mut Ui),
    contents: impl FnOnce(&mut Ui) -> R,
) -> R {
    ui.vertical(|ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 8.0;
        section_title(ui, title, action);
        let result = contents(ui);
        ui.add_space(4.0);
        result
    })
    .inner
}

/// Its first line alone, for what is laid out in a way of its own.
pub fn section_title(ui: &mut Ui, title: &str, action: impl FnOnce(&mut Ui)) {
    controls(ui, |ui| {
        right(ui, |ui| {
            action(ui);
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                heading(ui, title);
            });
        });
    });
}

/// What waits after the first one. The main button of a view is in the first, so
/// here a main button is a word like the others.
pub fn later<R>(ui: &mut Ui, contents: impl FnOnce(&mut Ui) -> R) -> R {
    let tag = UiStackInfo::default().with_tag(LATER);
    let builder = UiBuilder::new().ui_stack_info(tag);
    ui.scope_builder(builder, contents).inner
}

const LATER: &str = "later";

fn is_later(ui: &Ui) -> bool {
    ui.stack().iter().any(|part| part.info.tags.contains(LATER))
}

/// For the names in what waits: strong in the first, which is the one to answer now.
pub fn strong(ui: &Ui) -> FontId {
    match is_later(ui) {
        true => theme::medium(theme::BODY),
        false => theme::bold(theme::BODY),
    }
}

/// What is behind something, which tells a sheet or a menu from a view.
fn fill_below(ui: &Ui) -> Color32 {
    let mut fills = ui.stack().iter().map(|part| part.frame().fill);
    let nearest = fills.find(|fill| *fill != Color32::TRANSPARENT);
    nearest.unwrap_or(Palette::of(ui).page)
}

/// Something that begins further to the right.
pub fn indented<R>(ui: &mut Ui, by: f32, contents: impl FnOnce(&mut Ui) -> R) -> R {
    let margin = Margin {
        left: by as i8,
        ..Margin::ZERO
    };
    Frame::new().inner_margin(margin).show(ui, contents).inner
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

/// Marks the widget the keyboard acts on, inside its edge as in a list.
pub fn focus_ring(ui: &Ui, response: &Response, radius: u8) {
    ring(ui, response, response.rect, radius);
}

/// The same a little away from it.
pub(crate) fn ring_around(ui: &Ui, response: &Response, radius: u8) {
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
    let height = theme::pressable(ui, 32.0);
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
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 5.0), egui::Sense::hover());
    let share = share.clamp(0.0, 1.0);
    response.widget_info(|| egui::WidgetInfo::new(egui::Role::ProgressIndicator));
    ui.painter()
        .rect_filled(rect, CornerRadius::same(3), p.raised);
    let mut filled = rect;
    filled.set_width(rect.width() * share);
    ui.painter()
        .rect_filled(filled, CornerRadius::same(3), p.tone(tone));
}

/// Quoted text or code. On a tone it has none of its own.
pub fn well<R>(ui: &mut Ui, contents: impl FnOnce(&mut Ui) -> R) -> R {
    let frame = match fill_below(ui) == Palette::of(ui).page || look::is_on(ui) {
        true => raised(ui).inner_margin(Margin::symmetric(14, 12)),
        false => Frame::new(),
    };
    let shown = frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        contents(ui)
    });
    shown.inner
}

/// The next tone after the one that is behind it.
fn raised(ui: &Ui) -> Frame {
    let p = Palette::of(ui);
    let fill = match fill_below(ui) == p.page {
        true => p.card,
        false => p.raised,
    };
    Frame::new()
        .fill(fill)
        .corner_radius(CornerRadius::same(theme::ROUND))
}

/// Around something to write in, with a ring while the keyboard is there.
pub fn entry(ui: &Ui, focused: bool) -> Frame {
    entry_if(ui, focused, false)
}

/// The same, if what is written there may be refused.
fn entry_if(ui: &Ui, focused: bool, is_wrong: bool) -> Frame {
    let p = Palette::of(ui);
    let color = match (focused, is_wrong) {
        (true, false) => p.accent,
        (true, true) => p.bad,
        (false, _) => Color32::TRANSPARENT,
    };
    // The ring is outside, so that nothing moves when it comes.
    raised(ui)
        .stroke(Stroke::new(2.0, color))
        .outer_margin(Margin::same(-2))
}
