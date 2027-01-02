//! The messages of one conversation. Only the visible ones are laid out.

mod drawn;
mod edges;
mod folds;
mod items;
mod list;
mod steps;

pub use self::edges::{load_older, save};
use self::{
    drawn::measure,
    edges::{jump, none},
};

use std::{collections::HashMap, path::Path};

use eframe::egui::{Align, Frame, Layout, Margin, Rect, ScrollArea, Ui, UiBuilder, Vec2, pos2};
use murmur_core::Recipient;
use murmur_proto::{Attachment, EntryId, Failure, Request};

use super::{
    message::{self, Wish, draw},
    message_lines::{self, Above},
    painted,
};

use crate::{
    action::Action,
    app::App,
    icons,
    kit::{self, Button, marks::Place},
    text,
    theme::{self, Palette},
    threads::{self, Entry},
};

const BETWEEN: f32 = 4.0;
/// Below the last message, where its agent says what it does.
const BELOW: f32 = 12.0;
/// So far from the end the button to the newest shows.
const AWAY: f32 = 160.0;
/// Room above the first message while there are older ones.
const EARLIER: f32 = 40.0;

/// Where the messages are, without drawing all of them.
#[derive(Default)]
pub struct Heights {
    known: HashMap<EntryId, f32>,
    width: f32,
    /// How far it is scrolled, and whether that is the end.
    offset: f32,
    is_reading: bool,
    /// The first message on screen, and how far below the upper edge it began.
    /// It stays there, whatever changes above it.
    anchor: Option<(EntryId, f32)>,
    /// What stands above each message.
    above: Vec<Above>,
    /// What the agent did and which commands ran in it, between the messages.
    items: items::Items,
    /// Long exchanges between agents that are one line.
    folds: folds::Folds,
    /// For so many frames it stays where it is scrolled to, since something was opened
    /// there, whose height is not known yet.
    still: u8,
    /// The height of what the agent does now.
    tail: f32,
    pub is_away: bool,
    /// The message that the keys are in. It is drawn also while it is out of sight.
    held: Option<usize>,
}

impl Heights {
    /// Shows this message next, with some room above it.
    fn go_to(&mut self, id: EntryId, below: f32) {
        (self.is_reading, self.anchor) = (true, Some((id, below)));
    }

    fn above(&self, index: usize) -> f32 {
        let line = self.above.get(index).map_or(0.0, Above::height);
        let items = match self.folds.hides_above(index) {
            true => 0.0,
            false => self.items.height(index),
        };
        line + items + self.folds.height(index)
    }

    pub fn forget(&mut self, id: EntryId) {
        self.known.remove(&id);
    }

    /// What is out of sight need not be exact.
    fn of(&self, entry: &Entry) -> f32 {
        let known = self.known.get(&entry.id()).copied();
        known.unwrap_or_else(|| {
            let text = entry.message().map_or("", |message| message.text.as_str());
            let letters = (self.width.min(theme::TEXT) / 7.0).max(20.0);
            let lines = (text.len() as f32 / letters).ceil().clamp(1.0, 60.0);
            48.0 + lines * theme::LINE
        })
    }
}

/// Measures what is on screen and half a screen around it. Returns where each
/// message begins, and where it is scrolled to.
fn arrange(
    app: &App,
    ui: &mut Ui,
    with: &Recipient,
    entries: &[Entry],
    layout: &mut Heights,
    (top, view): (f32, f32),
) -> (Vec<f32>, f32) {
    let width = layout.width;
    let mut measured = |layout: &mut Heights, (index, entry): (usize, &Entry)| {
        if layout.folds.hides(index) {
            return 0.0;
        }
        let known = layout.known.entry(entry.id());
        *known.or_insert_with(|| measure(app, ui, with, entry, width)) + BETWEEN
    };
    let around = view * 0.5;
    let anchor = layout.anchor.filter(|_| layout.is_reading);
    let anchor = anchor.and_then(|(id, below)| {
        let place = entries.iter().position(|entry| entry.id() == id)?;
        Some((place, below))
    });
    match anchor {
        Some((place, below)) => {
            let mut left = view + around - below;
            for (index, entry) in entries.iter().enumerate().skip(place) {
                if left <= 0.0 {
                    break;
                }
                left -= measured(layout, (index, entry)) + layout.above(index);
            }
            let mut left = around + below;
            for (index, entry) in entries.iter().enumerate().take(place).rev() {
                if left <= 0.0 {
                    break;
                }
                left -= measured(layout, (index, entry)) + layout.above(index);
            }
        }
        None => {
            let mut left = view + around;
            for (index, entry) in entries.iter().enumerate().rev() {
                if left <= 0.0 {
                    break;
                }
                left -= measured(layout, (index, entry)) + layout.above(index);
            }
        }
    }
    let mut at = top;
    let mut places = Vec::with_capacity(entries.len() + 1);
    for (index, entry) in entries.iter().enumerate() {
        at += layout.above(index);
        places.push(at);
        if !layout.folds.hides(index) {
            at += layout.of(entry) + BETWEEN;
        }
    }
    places.push(at);
    let last = at + layout.tail + BELOW - view;
    let offset = match anchor {
        Some((place, below)) => (places[place] - below).min(last),
        None => last,
    };
    (places, offset.max(0.0))
}

pub fn show(app: &mut App, ui: &mut Ui, with: &Recipient) {
    let is_empty = |app: &App| {
        let thread = app.model.sorted.thread(with);
        thread.is_none_or(|thread| thread.entries.is_empty())
    };
    if is_empty(app) {
        return match items::alone(app, ui, with) {
            true => {}
            false => none(app, ui, with),
        };
    }
    let mut layout = std::mem::take(&mut app.talk.layout);
    begin(app, with, &mut layout);
    seek(app, with, &mut layout, ui.available_height());
    let is_older = kit::marks::within(ui, Place::Messages, |ui| {
        kit::to_edge(ui, |ui, width| {
            list::show(app, ui, with, &mut layout, width)
        })
    });
    if !layout.is_away && ui.input(|input| input.focused) {
        app.note_seen(with);
    }
    app.talk.layout = layout;
    // One that was out of sight opens its menu once it is there.
    let ctx = ui.ctx();
    (app.talk.more).take_if(|id| ctx.read_response(message::mark(*id)).is_some());
    if is_older {
        load_older(app);
    }
}

/// What was new when a conversation was opened keeps its line until it is left. The
/// first of them is at the top, if not all fit.
fn begin(app: &mut App, with: &Recipient, layout: &mut Heights) {
    if app.talk.fresh.is_some() || !app.model.history.loaded {
        return;
    }
    let (first, count) = app.unread(with);
    app.talk.fresh = Some((first, count));
    let thread = app.model.sorted.thread(with);
    app.talk.opened = thread.map_or(0, |thread| thread.last().millis);
    if let Some(first) = first.filter(|_| app.talk.seek.is_none()) {
        layout.go_to(first, 72.0);
    }
}

/// Goes to a message, also if it is not loaded yet.
fn seek(app: &mut App, with: &Recipient, layout: &mut Heights, view: f32) {
    let Some(id) = app.talk.seek else { return };
    let thread = app.model.sorted.thread(with);
    let mut entries = thread.iter().flat_map(|thread| &thread.entries);
    let found = entries.find(|entry| entry.copies.iter().any(|copy| copy.id == id));
    if let Some(found) = found.map(Entry::id) {
        layout.go_to(found, view * 0.3);
        (app.talk.found, app.talk.seek) = (Some(found), None);
        // One that is folded away is opened with all around it.
        app.talk.unfolded.insert(found);
        return;
    }
    if app.model.history.has_older() && app.model.history.failure.is_none() {
        load_older(app);
        return;
    }
    app.talk.seek = None;
    app.notices.problem(
        "This message was not found".into(),
        Failure {
            code: "window.message".into(),
            message: "it is not in this chat".into(),
            why: "its time to be kept is over, or it was to somebody else".into(),
            fix: "look for it in the other chats".into(),
        },
    );
}

/// Down to the newest message.
pub fn to_newest(app: &mut App) -> bool {
    (app.talk.layout.is_reading, app.talk.layout.is_away) = (false, false);
    true
}
