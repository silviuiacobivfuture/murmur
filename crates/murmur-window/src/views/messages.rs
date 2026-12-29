//! The messages of one conversation. Only the visible ones are laid out.

use std::{collections::HashMap, path::Path};

use eframe::egui::{Rect, ScrollArea, Ui, UiBuilder, Vec2, pos2};
use murmur_core::Recipient;
use murmur_proto::{Attachment, EntryId, Request};

use super::{
    composer,
    message::{Wish, draw},
};

use crate::{
    action::Action,
    app::App,
    icons,
    kit::{self, marks::Place},
    text, theme,
    threads::{self, Entry},
};

const BETWEEN: f32 = 8.0;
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
}

impl Heights {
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
            76.0 + lines * theme::LINE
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
            for entry in &entries[place..] {
                if left <= 0.0 {
                    break;
                }
                left -= measured(layout, entry);
            }
            let mut left = around + below;
            for entry in entries[..place].iter().rev() {
                if left <= 0.0 {
                    break;
                }
                left -= measured(layout, entry);
            }
        }
        None => {
            let mut left = view + around;
            for entry in entries.iter().rev() {
                if left <= 0.0 {
                    break;
                }
                left -= measured(layout, entry);
            }
        }
    }
    let mut at = top;
    let mut places = Vec::with_capacity(entries.len() + 1);
    for entry in entries {
        places.push(at);
        at += layout.of(entry) + BETWEEN;
    }
    places.push(at);
    let offset = match anchor {
        Some((place, below)) => places[place] - below,
        None => at - view,
    };
    (places, offset.max(0.0))
}

pub fn show(app: &mut App, ui: &mut Ui, with: &Recipient) {
    let is_empty = |app: &App| {
        let thread = app.model.sorted.thread(with);
        thread.is_none_or(|thread| thread.entries.is_empty())
    };
    if is_empty(app) {
        none(app, ui, with);
        return;
    }
    let mut layout = std::mem::take(&mut app.talk.layout);
    let is_older = kit::marks::within(ui, Place::Messages, |ui| {
        kit::to_edge(ui, |ui, width| list(app, ui, with, &mut layout, width))
    });
    app.talk.layout = layout;
    if is_older {
        load_older(app);
    }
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
    }
    let top = if more { EARLIER } else { 0.0 };
    let view = ui.available_height();
    let (places, offset) = arrange(shown, ui, with, entries, layout, (top, view));
    let height = places.last().copied().unwrap_or(top);
    let mut area = ScrollArea::vertical()
        .id_salt(("messages", with))
        .auto_shrink(false);
    if !layout.is_reading || (layout.offset - offset).abs() > 0.5 {
        area = area.vertical_scroll_offset(offset);
    }
    let (mut wish, mut scrolled) = (None, offset);
    let output = area.show_viewport(ui, |ui, viewport| {
        kit::marks::follow(ui);
        ui.set_height(height);
        ui.set_width(width);
        scrolled = viewport.min.y;
        let origin = ui.max_rect().min;
        if more && viewport.min.y < top {
            let place = Rect::from_min_size(origin, Vec2::new(width, 28.0));
            ui.scope_builder(UiBuilder::new().max_rect(place), |ui| {
                ui.vertical_centered(|ui| kit::faint(ui, "Loading earlier messages"));
            });
        }
        // One more at each side, where the keys can go.
        let first = places.partition_point(|at| *at <= viewport.min.y);
        let last = places.partition_point(|at| *at < viewport.max.y);
        let range = first.saturating_sub(2)..(last + 1).min(entries.len());
        for (entry, at) in entries[range.clone()].iter().zip(&places[range]) {
            let tall = layout.of(entry);
            let corner = pos2(origin.x, origin.y + at);
            let place = Rect::from_min_size(corner, Vec2::new(width, tall));
            let builder = UiBuilder::new().id_salt(entry.id()).max_rect(place);
            let drawn = ui.scope_builder(builder, |ui| {
                draw(shown, ui, with, entry, &mut wish);
            });
            let actual = drawn.response.rect.height();
            if (actual - tall).abs() > 0.5 {
                layout.known.insert(entry.id(), actual);
                ui.ctx().request_repaint();
            }
        }
    });
    let offset = scrolled;
    layout.offset = offset;
    layout.is_reading = offset < height - output.inner_rect.height() - 1.0;
    let first = places.partition_point(|at| *at < offset);
    let first = first.min(entries.len() - 1);
    layout.anchor = Some((entries[first].id(), places[first] - offset));
    if let Some(wish) = wish {
        grant(app, with, layout, wish);
    }
    more && offset < top + 200.0
}

fn grant(app: &mut App, with: &Recipient, layout: &mut Heights, wish: Wish) {
    match wish {
        Wish::Reply(id, start) => {
            app.talk.drafts.entry(with.clone()).or_default().reply = Some((id, start));
            app.talk.focus = true;
        }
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

pub fn load_older(app: &mut App) {
    let history = &app.model.history;
    // After an error it is up to the Human to try again.
    if history.loading || history.failure.is_some() || !app.model.is_online() {
        return;
    }
    if let Some(before) = app.model.history.oldest() {
        app.model.history.loading = app.link.older(before);
    }
}

fn none(app: &mut App, ui: &mut Ui, with: &Recipient) {
    if !app.model.history.loaded {
        kit::loading(ui, "Loading messages");
        return;
    }
    if app.model.history.has_older() {
        load_older(app);
        kit::loading(ui, "Looking for earlier messages");
        return;
    }
    let title = format!("No messages with {} yet", app.model.words_of(with));
    kit::empty(
        ui,
        icons::CHAT_TEXT,
        &title,
        if composer::nobody(app, with).is_some() {
            "You can write to it once an agent is in this team. Add one in Teams."
        } else {
            "Write below. Your own messages are delivered without approval, unless the agent's \
             policy is Inbox or Block."
        },
    );
}

/// Draws without showing anything, to learn the height.
fn measure(app: &App, ui: &mut Ui, with: &Recipient, entry: &Entry, width: f32) -> f32 {
    let place = Rect::from_min_size(ui.cursor().min, Vec2::new(width, 0.0));
    let builder = UiBuilder::new()
        .id_salt(("measure", entry.id()))
        .max_rect(place)
        .invisible();
    let mut child = ui.new_child(builder);
    draw(app, &mut child, with, entry, &mut None);
    child.min_rect().height()
}

/// Asks the daemon to write a file into the Human's folder. The daemon chooses
/// the final name, so the sender's name is never used as a path here.
pub fn save(app: &mut App, file: &Attachment) {
    let folder = app.save_folder();
    save_to(app, file, &folder);
}

fn save_to(app: &mut App, file: &Attachment, folder: &Path) {
    app.act(
        Action::Save(text::one_line(&file.name, 80)),
        Request::SaveFile {
            hash: file.hash,
            folder: folder.to_owned(),
            packed: false,
        },
    );
}
