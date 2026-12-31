//! Search in the open conversation, over what is loaded. More of it can be fetched.

use eframe::egui::{Id, Key, Modifiers, Ui};
use murmur_core::Recipient;
use murmur_proto::EntryId;

use super::messages;
use crate::{
    app::App,
    icons,
    kit::{self, Button, Field, icon_button, icon_button_if},
    text,
    threads::Entry,
};

/// All messages that hold what is looked for, oldest first.
fn found(app: &App, with: &Recipient) -> Vec<EntryId> {
    let find = app.talk.finding();
    let thread = app.model.sorted.thread(with).filter(|_| !find.is_empty());
    let entries = thread.map_or(&[][..], |thread| &thread.entries);
    let holds = |entry: &&Entry| {
        entry.message().is_some_and(|message| {
            let files = message.attachments.iter();
            message.text.to_lowercase().contains(&find)
                || files
                    .map(|file| file.name.to_lowercase())
                    .any(|name| name.contains(&find))
        })
    };
    entries.iter().filter(holds).map(Entry::id).collect()
}

/// Going through a long conversation takes too long for every frame.
#[derive(Clone, Default)]
struct Known {
    sign: (String, u64, String),
    found: std::sync::Arc<[EntryId]>,
}

pub fn open(app: &mut App) -> bool {
    if app.talk.selected.is_none() {
        return false;
    }
    app.talk.find.get_or_insert_default();
    app.talk.find_focus = true;
    true
}

/// Where one types what is looked for.
pub fn field() -> Id {
    Id::unique(("field", "find here"))
}

/// Returns whether it was open.
pub fn close(app: &mut App) -> bool {
    app.talk.found = None;
    app.talk.find.take().is_some()
}

pub fn show(app: &mut App, ui: &mut Ui, with: &Recipient) {
    let Some(mut find) = app.talk.find.clone() else {
        return;
    };
    let id = Id::unique("found here");
    let sign = (
        app.talk.finding(),
        app.model.history.version,
        with.to_string(),
    );
    let mut known: Known = ui.data(|data| data.get_temp(id)).unwrap_or_default();
    if known.sign != sign {
        let found = found(app, with).into();
        known = Known { sign, found };
        ui.data_mut(|data| data.insert_temp(id, known.clone()));
    }
    let all = &known.found;
    let is_asked = !app.talk.finding().is_empty();
    let place = app.talk.found;
    let place = place.and_then(|id| all.iter().position(|one| *one == id));
    let said = match (is_asked, all.len(), place) {
        (false, ..) => "At least two letters".to_owned(),
        (_, 0, _) => "Nothing found".to_owned(),
        (_, count, None) => count.to_string(),
        (_, count, Some(place)) => format!("{} of {count}", place + 1),
    };
    let blocked = all.is_empty().then_some(said.as_str());
    let mut step = 0;
    kit::controls(ui, |ui| {
        kit::right(ui, |ui| {
            if icon_button(ui, icons::X, "Close the search (Escape)").clicked() {
                close(app);
            }
            let next = "The next one (Shift+Enter)";
            if icon_button_if(ui, icons::ARROW_DOWN, next, blocked).clicked() {
                step = 1;
            }
            let before = "The one before (Enter)";
            if icon_button_if(ui, icons::ARROW_UP, before, blocked).clicked() {
                step = -1;
            }
            let field = Field::new("find here", "Search in this conversation");
            let field = field.icon(icons::MAGNIFYING_GLASS).show(ui, &mut find);
            if std::mem::take(&mut app.talk.find_focus) {
                field.request_focus();
            }
            if app.talk.find.as_ref().is_some_and(|last| *last != find) {
                (app.talk.find, app.talk.found) = (Some(find), None);
            }
            // The field gives the focus away with Enter.
            if field.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter)) {
                let is_next = ui.input(|input| input.modifiers.shift);
                step = if is_next { 1 } else { -1 };
                field.request_focus();
            }
            if (field.has_focus() || field.lost_focus())
                && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape))
            {
                close(app);
            }
        });
    });
    if step != 0 && !all.is_empty() {
        let count = all.len() as isize;
        let next = place.map_or(count - 1, |place| (place as isize + step).rem_euclid(count));
        app.talk.seek = all.get(next as usize).copied();
    }
    kit::small_controls(ui, |ui| {
        kit::faint(ui, said.as_str());
        let oldest = app.model.history.oldest();
        if let Some(oldest) = oldest.filter(|_| is_asked && app.model.history.has_older()) {
            let is_loading = app.model.history.loading;
            let label = match is_loading {
                true => "Looking further back".to_owned(),
                false => {
                    let day = text::day_name(oldest.millis, text::now());
                    format!("Searched back to {day}. Look further back")
                }
            };
            let busy = is_loading.then_some("It is loading");
            let button = Button::new(&label).small();
            if ui
                .add(button.blocked(app.model.blocked().or(busy)))
                .clicked()
            {
                app.model.history.failure = None;
                messages::load_older(app);
            }
        }
    });
}
