//! The messages of one conversation. Only the visible ones are laid out.

mod drawn;
mod edges;
mod runs;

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
    /// What stands above each message, and for which history that is.
    above: (Option<(u64, usize)>, Vec<Above>),
    /// The commands that ran in the agent.
    runs: runs::Runs,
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
        self.above.1.get(index).map_or(0.0, Above::height) + self.runs.height(index)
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
    let mut measured = |layout: &mut Heights, entry: &Entry| {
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
                left -= measured(layout, entry) + layout.above(index);
            }
            let mut left = around + below;
            for (index, entry) in entries.iter().enumerate().take(place).rev() {
                if left <= 0.0 {
                    break;
                }
                left -= measured(layout, entry) + layout.above(index);
            }
        }
        None => {
            let mut left = view + around;
            for (index, entry) in entries.iter().enumerate().rev() {
                if left <= 0.0 {
                    break;
                }
                left -= measured(layout, entry) + layout.above(index);
            }
        }
    }
    let mut at = top;
    let mut places = Vec::with_capacity(entries.len() + 1);
    for (index, entry) in entries.iter().enumerate() {
        at += layout.above(index);
        places.push(at);
        at += layout.of(entry) + BETWEEN;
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
        return match app.runs(with).to_vec() {
            all if all.is_empty() => none(app, ui, with),
            all => runs::alone(app, ui, with, &all),
        };
    }
    let mut layout = std::mem::take(&mut app.talk.layout);
    begin(app, with, &mut layout);
    seek(app, with, &mut layout, ui.available_height());
    let is_older = kit::marks::within(ui, Place::Messages, |ui| {
        kit::to_edge(ui, |ui, width| list(app, ui, with, &mut layout, width))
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

/// Returns whether the start of what is loaded comes near.
fn list(app: &mut App, ui: &mut Ui, with: &Recipient, layout: &mut Heights, width: f32) -> bool {
    let shown = &*app;
    let thread = shown.model.sorted.thread(with);
    let entries = thread.map_or(&[][..], |thread| &thread.entries);
    let more = shown.model.history.has_older();
    if (layout.width - width).abs() > 0.5 {
        layout.width = width;
        layout.known.clear();
        layout.runs.forget_width();
    }
    let sign = (shown.model.history.version, entries.len());
    if layout.above.0 != Some(sign) {
        layout.above = (Some(sign), message_lines::above(entries, shown.talk.fresh));
    }
    layout.runs.place(shown.runs(with), entries, more);
    let top = if more { EARLIER } else { 0.0 };
    let view = ui.available_height();
    let (places, offset) = arrange(shown, ui, with, entries, layout, (top, view));
    let end = places.last().copied().unwrap_or(top);
    let height = end + layout.tail + BELOW;
    let mut area = ScrollArea::vertical()
        .id_salt(("messages", with))
        .auto_shrink(false);
    if !layout.is_reading || (layout.offset - offset).abs() > 0.5 {
        area = area.vertical_scroll_offset(offset);
    }
    let (mut wish, mut scrolled) = (None, offset);
    let mut rerun = None;
    let mut press = None;
    let (mut is_asked_again, mut is_sought) = (false, false);
    let output = area.show_viewport(ui, |ui, viewport| {
        kit::marks::follow(ui);
        ui.set_height(height);
        ui.set_width(width);
        scrolled = viewport.min.y;
        let origin = ui.max_rect().min;
        if more && viewport.min.y < top {
            let place = Rect::from_min_size(origin, Vec2::new(width, 28.0));
            ui.scope_builder(UiBuilder::new().max_rect(place), |ui| {
                ui.vertical_centered(|ui| match shown.model.history.failure.is_some() {
                    true => {
                        let button = Button::new("Load earlier messages").small();
                        let button = button.blocked(shown.model.blocked());
                        is_asked_again = ui.add(button).clicked();
                    }
                    false => {
                        kit::faint(ui, "Loading earlier messages");
                    }
                });
            });
        }
        // One more at each side, where the keys can go.
        let first = places.partition_point(|at| *at <= viewport.min.y);
        let last = places.partition_point(|at| *at < viewport.max.y);
        let range = first.saturating_sub(2)..(last + 1).min(entries.len());
        let held = layout
            .held
            .take()
            .filter(|one| !range.contains(one) && *one < entries.len());
        for index in range.chain(held) {
            let (entry, at) = (&entries[index], places[index]);
            let tall = layout.of(entry);
            let corner = pos2(origin.x, origin.y + at);
            if let Some(above) = layout.above.1.get(index) {
                let tall = above.height();
                let place = corner - Vec2::new(0.0, tall);
                message_lines::draw(
                    ui,
                    above,
                    Rect::from_min_size(place, Vec2::new(width, tall)),
                );
                let high = layout.runs.height(index);
                let place = place - Vec2::new(0.0, high);
                let place = Rect::from_min_size(place, Vec2::new(width, high));
                rerun = layout.runs.draw(ui, index, place).or(rerun.take());
            }
            let place = Rect::from_min_size(corner, Vec2::new(width, tall));
            let builder = drawn::part(ui, entry, place);
            let drawn = ui.scope_builder(builder, |ui| {
                draw(shown, ui, with, entry, &mut wish);
            });
            if let Some(is_seen) = drawn::has_keys(ui, drawn.response.rect) {
                layout.held = Some(index);
                is_sought |= !is_seen;
            }
            let actual = drawn.response.rect.height();
            if (actual - tall).abs() > 0.5 {
                layout.known.insert(entry.id(), actual);
                ui.ctx().request_repaint();
            }
        }
        let place = Rect::from_min_size(pos2(origin.x, origin.y + end), Vec2::new(width, 0.0));
        let builder = UiBuilder::new().id_salt("now").max_rect(place);
        let tail = ui.scope_builder(builder, |ui| {
            rerun = layout.runs.draw_rest(ui).or(rerun.take());
            press = message_lines::now(shown, ui, with);
        });
        let tail = tail.response.rect.height();
        if (layout.tail - tail).abs() > 0.5 {
            layout.tail = tail;
            ui.ctx().request_repaint();
        }
    });
    let offset = scrolled;
    layout.offset = offset;
    let left = height - output.inner_rect.height() - offset;
    (layout.is_reading, layout.is_away) = (left > 1.0 || is_sought, left > AWAY);
    if layout.is_away {
        jump(shown, ui, with, layout, output.inner_rect);
    }
    let first = places.partition_point(|at| *at < offset);
    let first = first.min(entries.len() - 1);
    layout.anchor = Some((entries[first].id(), places[first] - offset));
    if let Some(run) = rerun {
        runs::put_again(app, with, &run);
    }
    if let Some(press) = press {
        press.carry_out(app);
    }
    if let Some(wish) = wish {
        grant(app, ui, with, layout, wish);
    }
    if is_asked_again {
        app.model.history.failure = None;
    }
    more && offset < top + 200.0
}

fn grant(app: &mut App, ui: &Ui, with: &Recipient, layout: &mut Heights, wish: Wish) {
    match wish {
        Wish::Way(id, way) => {
            let thread = app.model.sorted.thread(with);
            let mut entries = thread.iter().flat_map(|thread| &thread.entries);
            if let Some(entry) = entries.find(|entry| entry.id() == id).cloned() {
                app.go_way(with, &entry, way);
            }
        }
        Wish::Jump(id) => app.talk.seek = Some(id),
        Wish::Go(goes) => painted::go(app, ui, goes),
        Wish::See(id, index) => app.view_message(with, id, index),
        Wish::Expand(id) => {
            if !app.talk.expanded.remove(&id) {
                app.talk.expanded.insert(id);
            }
            // What was opened stays where it is, also at the end.
            (layout.is_reading, _) = (true, layout.forget(id));
        }
        Wish::Save(file) => save(app, &file),
        Wish::Answer(ids, allow) => {
            let status = app.model.status.clone();
            let here = app.here();
            let open = status.iter().flat_map(|status| &status.approvals);
            for item in open.filter(|item| ids.contains(&item.id)) {
                if let Some(message) = threads::message(item) {
                    super::waiting::decide(app, &here, item, message, allow);
                }
            }
        }
    }
}
