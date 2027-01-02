//! A message that passed between two agents, in the chat of each of the two. It has a whole
//! outline and no ground, so that it is neither the Human nor an answer to them.

use eframe::egui::{Frame, Margin, Stroke, Ui};
use murmur_core::Recipient;
use murmur_proto::EntryId;

use super::message::Wish;
use crate::{
    app::App,
    icons, kit,
    looks::{Who, Whose},
    theme::{self, Palette, Tone},
    threads::Entry,
};

/// How far it stands in from both sides, where words of the Human and answers reach one.
const INSET: f32 = 28.0;

/// The other side of a message between agents, seen from the chat of one of them. `None` if
/// a Human wrote it, or if it answers one.
pub fn partner(app: &App, with: &Recipient, entry: &Entry) -> Option<Recipient> {
    let Recipient::Agent(here) = with else {
        return None;
    };
    let message = entry.message()?;
    let author = app.model.names.author(&entry.item, message)?;
    if author != *here {
        return Some(Recipient::Agent(author));
    }
    let to = app.model.names.receiver(message);
    if to == *here {
        return None;
    }
    Some(match &message.group {
        Some(name) => Recipient::Group(name.clone()),
        None => Recipient::Agent(to),
    })
}

/// Where the same message stands in the chat of the other side.
pub fn across(app: &App, with: &Recipient, entry: &Entry) -> Option<(Recipient, EntryId)> {
    let other = partner(app, with, entry)?;
    let thread = app.model.sorted.thread(&other)?;
    let is_same = |one: &&Entry| {
        let mut copies = one.copies.iter();
        copies.any(|copy| entry.copies.iter().any(|known| known.id == copy.id))
    };
    let found = thread.entries.iter().rev().find(is_same)?;
    Some((other, found.id()))
}

/// Its outline has the colour of whoever wrote it.
pub fn outlined(ui: &mut Ui, whose: Whose, contents: impl FnOnce(&mut Ui)) {
    let color = whose.color(&Palette::of(ui));
    let inset = if theme::is_small(ui) { 0.0 } else { INSET };
    let room = ui.available_width() - 2.0 * inset;
    kit::indented(ui, inset, |ui| {
        ui.set_max_width(room.min(theme::TEXT + 2.0 * INSET));
        let frame = Frame::new()
            .stroke(Stroke::new(1.0, color))
            .corner_radius(theme::ROUND)
            .inner_margin(Margin::symmetric(13, 9));
        frame.show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 4.0;
            contents(ui);
        });
    });
}

/// Says in words what the outline says.
pub fn mark(ui: &mut Ui, words: &str) {
    kit::badge(ui, icons::ARROWS_LEFT_RIGHT, words, Tone::Plain);
}

/// Which way it went, who wrote it and to whom, and the way to the other chat.
pub fn head(
    app: &App,
    ui: &mut Ui,
    entry: &Entry,
    (with, other, who): (&Recipient, &Recipient, &Who),
    wish: &mut Option<Wish>,
) {
    let Some(message) = entry.message() else {
        return;
    };
    let Some(author) = app.model.names.author(&entry.item, message) else {
        return;
    };
    let is_from_here = *with == Recipient::Agent(author.clone());
    kit::small_controls(ui, |ui| {
        kit::right(ui, |ui| {
            if let Some((other, id)) = across(app, with, entry) {
                let name = format!("See it in the chat of {}", app.model.words_of(&other));
                if kit::icon_button(ui, icons::CHAT_TEXT, &name).clicked() {
                    *wish = Some(Wish::Across(other, id));
                }
            }
            let left = eframe::egui::Layout::left_to_right(eframe::egui::Align::Center);
            ui.with_layout(left, |ui| {
                mark(
                    ui,
                    match (is_from_here, other) {
                        (true, Recipient::Group(_)) => "To several agents",
                        (true, Recipient::Agent(_)) => "To another agent",
                        (false, _) => "From another agent",
                    },
                );
                let status = app.model.status.as_ref();
                if let Some(room) = status.and_then(|status| status.room.as_ref()) {
                    kit::faint(ui, format!("in {room}"));
                }
            });
        });
    });
    let to = match is_from_here {
        true => other.clone(),
        false => match &message.group {
            Some(name) => Recipient::Group(name.clone()),
            None => with.clone(),
        },
    };
    let from = |ui: &mut Ui| {
        let named = app.model.named(&author);
        kit::who_name(ui, who, &named, theme::bold(theme::BODY), "")
            .on_hover_text(author.to_string());
    };
    let goes = |ui: &mut Ui| {
        kit::icon(ui, icons::CARET_RIGHT, theme::ICON_SMALL, Tone::Plain).on_hover_text("To");
        kit::faint(ui, "to");
        let look = app.model.look_with(&to);
        kit::who_mark(ui, look.whose, &app.model.words_of(&to)).on_hover_text(to.to_string());
    };
    // Two names do not fit beside each other on a small window.
    if theme::is_small(ui) {
        kit::line(ui, 22.0, from);
        kit::line(ui, 22.0, goes);
        return;
    }
    kit::line(ui, 24.0, |ui| {
        let half = ui.available_width() * 0.55;
        ui.scope(|ui| {
            ui.set_max_width(half);
            from(ui);
        });
        goes(ui);
    });
}
