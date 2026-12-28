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
    icons, kit, text,
    threads::{self, Entry},
};

/// Messages added each time the start is reached.
const STEP: usize = 60;
const BETWEEN: f32 = 6.0;

/// Measured heights, needed to place messages without drawing all of them.
pub struct Heights {
    known: HashMap<EntryId, f32>,
    width: f32,
    /// How many of the latest messages can be scrolled to.
    shown: usize,
    /// The first message and total height in the last frame.
    before: Option<(EntryId, f32)>,
}

impl Default for Heights {
    fn default() -> Self {
        Self {
            known: HashMap::new(),
            width: 0.0,
            shown: STEP,
            before: None,
        }
    }
}

pub fn show(app: &mut App, ui: &mut Ui, with: &Recipient) {
    let entries = app
        .model
        .sorted
        .thread(with)
        .map_or_else(Vec::new, |thread| {
            let hidden = thread.entries.len().saturating_sub(app.talk.layout.shown);
            thread.entries[hidden..].to_vec()
        });
    if entries.is_empty() {
        none(app, ui, with);
        return;
    }
    let total = app.model.sorted.thread(with).map_or(0, |t| t.entries.len());
    let more = total > entries.len() || app.model.history.has_older();

    let width = ui.available_width() - 6.0;
    if (app.talk.layout.width - width).abs() > 0.5 {
        app.talk.layout.width = width;
        app.talk.layout.known.clear();
    }
    let mut wish = None;
    for entry in &entries {
        if !app.talk.layout.known.contains_key(&entry.id()) {
            let height = measure(app, ui, with, entry, width);
            app.talk.layout.known.insert(entry.id(), height);
        }
    }
    let top = if more { 40.0 } else { 0.0 };
    let height = entries
        .iter()
        .map(|entry| height_of(app, entry) + BETWEEN)
        .sum::<f32>()
        + top;

    let mut area = ScrollArea::vertical()
        .id_salt(("messages", with))
        .auto_shrink(false)
        .stick_to_bottom(true);
    let first = entries.first().map(Entry::id);
    let grown = app
        .talk
        .layout
        .before
        .filter(|(earlier, _)| Some(*earlier) != first)
        .map(|(_, earlier)| height - earlier);
    if let Some(grown) = grown.filter(|grown| *grown > 0.0) {
        // Older messages were added above: keep the same ones in view.
        area = area.vertical_scroll_offset(grown);
    }
    app.talk.layout.before = first.map(|first| (first, height));

    let output = area.show_viewport(ui, |ui, viewport| {
        ui.set_height(height);
        ui.set_width(width);
        let origin = ui.max_rect().min;
        if more && viewport.min.y < top {
            let place = Rect::from_min_size(origin, Vec2::new(width, 28.0));
            ui.scope_builder(UiBuilder::new().max_rect(place), |ui| {
                ui.vertical_centered(|ui| kit::faint(ui, "Loading earlier messages"));
            });
        }
        let mut y = top;
        for entry in &entries {
            let tall = height_of(app, entry);
            if y + tall >= viewport.min.y && y <= viewport.max.y {
                let place =
                    Rect::from_min_size(pos2(origin.x, origin.y + y), Vec2::new(width, tall));
                let builder = UiBuilder::new().id_salt(entry.id()).max_rect(place);
                let drawn = ui.scope_builder(builder, |ui| {
                    draw(app, ui, with, entry, &mut wish);
                });
                let actual = drawn.response.rect.height();
                if (actual - tall).abs() > 0.5 {
                    app.talk.layout.known.insert(entry.id(), actual);
                    ui.ctx().request_repaint();
                }
            }
            y += tall + BETWEEN;
        }
    });
    if more && output.state.clamped_offset().y < top + 200.0 {
        earlier(app, ui, total > entries.len());
    }
    match wish {
        Some(Wish::Reply(id, start)) => {
            app.talk.drafts.entry(with.clone()).or_default().reply = Some((id, start));
            app.talk.focus = true;
        }
        Some(Wish::Expand(id)) => {
            if !app.talk.expanded.remove(&id) {
                app.talk.expanded.insert(id);
            }
            app.talk.layout.known.remove(&id);
        }
        Some(Wish::Save(file)) => save(app, &file),
        Some(Wish::Answer(ids, allow)) => {
            let status = app.model.status.clone();
            let here = app.here();
            let open = status.iter().flat_map(|status| &status.approvals);
            for item in open.filter(|item| ids.contains(&item.id)) {
                if let Some(message) = threads::message(item) {
                    super::waiting::decide(app, &here, item, message, allow);
                }
            }
        }
        None => {}
    }
}

fn height_of(app: &App, entry: &Entry) -> f32 {
    app.talk
        .layout
        .known
        .get(&entry.id())
        .copied()
        .unwrap_or(60.0)
}

fn earlier(app: &mut App, ui: &Ui, loaded: bool) {
    if loaded {
        app.talk.layout.shown += STEP;
        ui.ctx().request_repaint();
    } else {
        load_older(app);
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
    let title = format!("No messages with {} yet", app.model.title_of(with));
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
