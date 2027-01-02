//! One message: who wrote it, its text and files, and how far it got.

use eframe::egui::{Align, Frame, Id, Layout, Margin, Rect, Sense, Shape, Ui, UiBuilder, Vec2};
use murmur_core::Recipient;
use murmur_proto::{Attachment, EntryId, Message};

use super::{
    file_line, message_between as between, message_foot,
    message_head::{is_own, quote, title},
    painted::{self, Goes},
    waiting::{self, buttons, is_answering},
    ways::Way,
};
use crate::{
    app::App,
    format::Block,
    kit::{self, Button},
    looks::Whose,
    text,
    theme::{self, Palette},
    threads::Entry,
};

/// Longer texts are cut until they are expanded.
const EXCERPT: usize = 2_500;
/// How wide one's own words are at least beside a title.
const LEAST: f32 = 300.0;

/// What the Human asked for on a message.
pub enum Wish {
    Way(EntryId, Way),
    Expand(EntryId),
    Save(Attachment),
    /// A file of this message, large.
    See(EntryId, usize),
    /// To the message that this one answers.
    Jump(EntryId),
    Go(Goes),
    /// To the same message in the chat of the other agent.
    Across(Recipient, EntryId),
    /// Whether these copies may be delivered.
    Answer(Vec<EntryId>, bool),
}

/// What somebody said. Words that count as the Human's own, which are in `mine`, lie at the right
/// on a tone, about as wide as they are. An empty text needs all of the room.
pub fn said(ui: &mut Ui, mine: Option<(Whose, &str)>, contents: impl FnOnce(&mut Ui)) -> Rect {
    match mine {
        Some((whose, words)) => bubble(ui, words, LEAST, (whose, true), contents),
        None => {
            let margin = Margin {
                top: 8,
                bottom: 12,
                ..Margin::ZERO
            };
            framed(ui, Frame::new().inner_margin(margin), contents)
        }
    }
}

/// Words on the tone of whoever said them, at the right if they are the Human's own.
pub fn bubble(
    ui: &mut Ui,
    words: &str,
    least: f32,
    (whose, is_mine): (Whose, bool),
    contents: impl FnOnce(&mut Ui),
) -> Rect {
    let margin = Margin::symmetric(14, 10);
    let all = ui.available_width();
    let share = if is_mine { 0.84 } else { 1.0 };
    let widest = (all * share).min(theme::TEXT + margin.sum().x);
    let width = match words {
        "" => widest,
        words => {
            let shown: String = words.chars().take(400).collect();
            let (font, color) = (theme::regular(theme::BODY), Palette::of(ui).text);
            let inside = widest - margin.sum().x;
            let words = ui.painter().layout(shown, font, color, inside);
            (words.size().x + margin.sum().x + 2.0).clamp(least.min(widest), widest)
        }
    };
    let mut place = ui.available_rect_before_wrap();
    match is_mine {
        true => place.min.x += all - width,
        false => place.max.x = place.min.x + width,
    }
    let behind = ui.painter().add(Shape::Noop);
    let down = Layout::top_down(Align::Min);
    let builder = UiBuilder::new().max_rect(place).layout(down);
    let frame = Frame::new().inner_margin(margin);
    let shown = ui.scope_builder(builder, |ui| framed(ui, frame, contents));
    let ground = kit::who_ground(ui, shown.inner, whose, is_mine);
    ui.painter().set(behind, ground);
    shown.inner
}

fn framed(ui: &mut Ui, frame: Frame, contents: impl FnOnce(&mut Ui)) -> Rect {
    let shown = frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 4.0;
        contents(ui);
    });
    shown.response.rect
}

/// Names a message for the keys.
pub fn mark(id: EntryId) -> Id {
    Id::unique(("message", id))
}

pub fn draw(app: &App, ui: &mut Ui, with: &Recipient, entry: &Entry, wish: &mut Option<Wish>) {
    let Some(message) = entry.message() else {
        return;
    };
    let author = app.model.names.author(&entry.item, message);
    let who = app.model.look_of_writer(&entry.item, author.as_ref());
    let id = mark(entry.id());
    let is_mine = is_own(&who);
    let margin = Margin::symmetric(0, 6);
    let rect = framed(ui, Frame::new().inner_margin(margin), |ui| {
        let contents = |ui: &mut Ui, wish: &mut Option<Wish>| {
            ui.spacing_mut().item_spacing.y = 6.0;
            if let Some(answered) = message.reply_to {
                quote(app, ui, answered, wish);
            }
            body(app, ui, entry, message, wish);
            for (index, file) in message.attachments.iter().enumerate() {
                let space = Vec2::new(ui.available_width().min(PICTURE.x), PICTURE.y);
                let line = |ui: &mut Ui| file_line::show(app, ui, file, space);
                match ui.push_id(index, line).inner {
                    Some(file_line::Wish::Open) => *wish = Some(Wish::See(entry.id(), index)),
                    Some(file_line::Wish::Save) => *wish = Some(Wish::Save(file.clone())),
                    Some(file_line::Wish::Remove) | None => {}
                }
            }
        };
        let is_here = is_marked(ui, entry.id());
        if let Some(other) = between::partner(app, with, entry) {
            between::outlined(ui, who.whose, |ui| {
                between::head(app, ui, entry, (with, &other, &who), wish);
                contents(ui, wish);
                message_foot::show(app, ui, entry, false, is_here, wish);
                question(app, ui, entry, wish);
            });
            return;
        }
        title(app, ui, with, entry, (message, &who));
        let words = width_of(ui, message);
        bubble(ui, words, 48.0, (who.whose, is_mine), |ui| {
            contents(ui, wish)
        });
        message_foot::show(app, ui, entry, is_mine, is_here, wish);
        question(app, ui, entry, wish);
    });
    if !ui.is_visible() {
        return;
    }
    if app.talk.found == Some(entry.id()) {
        let tone = Palette::of(ui).accent.gamma_multiply(0.12);
        let over = Vec2::new(8.0, 0.0);
        // The list ends where the words do.
        let mut painter = ui.painter().clone();
        painter.set_clip_rect(ui.clip_rect().expand2(over));
        painter.rect_filled(rect.expand2(over), theme::ROUND, tone);
    }
    let response = ui.interact(rect, id, Sense::focusable_noninteractive());
    kit::marks::note(ui, id, rect, false);
    kit::focus_ring(ui, &response, theme::ROUND);
}

/// The words that decide how wide a message is, or none if it needs all of the room.
fn width_of<'a>(ui: &Ui, message: &'a Message) -> &'a str {
    let blocks = painted::blocks(ui, text::start(&message.text, EXCERPT));
    let is_wide = |block: &Block| matches!(block, Block::Code { .. } | Block::Table(_));
    let needs_all =
        !message.attachments.is_empty() || message.reply_to.is_some() || blocks.iter().any(is_wide);
    if needs_all { "" } else { &message.text }
}

/// Whether the pointer or the keyboard is on a message.
fn is_marked(ui: &Ui, id: EntryId) -> bool {
    // As it was drawn in the last frame.
    let Some(last) = ui.ctx().read_response(mark(id)) else {
        return false;
    };
    let focused = ui.memory(|memory| memory.focused());
    let inside = focused.and_then(|id| ui.ctx().read_response(id));
    last.has_focus()
        || inside.is_some_and(|inside| last.rect.contains(inside.rect.center()))
        || ui.rect_contains_pointer(last.rect)
}

fn body(app: &App, ui: &mut Ui, entry: &Entry, message: &Message, wish: &mut Option<Wish>) {
    if message.text.trim().is_empty() {
        return;
    }
    let expanded = app.talk.expanded.contains(&entry.id());
    let shown = match expanded {
        true => &message.text,
        false => text::start(&message.text, EXCERPT),
    };
    let cut = shown.len() < message.text.len();
    // Lines longer than this are hard to read.
    let width = ui.available_width().min(theme::TEXT);
    ui.scope(|ui| {
        ui.set_max_width(width);
        if let Some(goes) = painted::show(app, ui, shown, &app.talk.finding()) {
            *wish = Some(Wish::Go(goes));
        }
    });
    if cut || expanded {
        let label = if expanded {
            "Show less"
        } else {
            "Show the whole message"
        };
        if ui.add(Button::new(label).small()).clicked() {
            *wish = Some(Wish::Expand(entry.id()));
        }
    }
}

/// The most a picture takes up in a conversation.
const PICTURE: Vec2 = Vec2::new(420.0, 260.0);

/// The answer can be given where the message is read.
fn question(app: &App, ui: &mut Ui, entry: &Entry, wish: &mut Option<Wish>) {
    let Some(status) = &app.model.status else {
        return;
    };
    let is_copy = |id| entry.copies.iter().any(|copy| copy.id == id);
    let open = status.approvals.iter();
    let here = app.here();
    let open = open.filter(|item| is_copy(item.id) && !is_answering(app, &here, item));
    let open: Vec<_> = open.collect();
    let Some(first) = open.first() else {
        return;
    };
    waiting::context(ui, first);
    let ids: Vec<_> = open.iter().map(|item| item.id).collect();
    kit::controls(ui, |ui| {
        if let Some(allow) = buttons(ui, app.model.blocked()) {
            *wish = Some(Wish::Answer(ids, allow));
        }
        kit::faint(ui, "Not delivered until you answer");
    });
}
