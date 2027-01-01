//! Everything that was put on the shared clipboard.

use std::sync::Arc;

use eframe::egui::{
    self, Align, Id, Key, Label, Layout, Modifiers, RichText, ScrollArea, Ui, Vec2,
};
use murmur_proto::{EntryId, Event, Item};

use super::messages;
use crate::{
    app::App,
    icons,
    kit::{self, Button, Field, Row},
    look,
    overlays::{Overlay, files::FilePicker},
    text,
    theme::{self, Palette, Tone},
};

const SPLIT: f32 = 620.0;
const LINE: f32 = 52.0;
const BETWEEN: f32 = 24.0;
/// Longer texts are cut in the preview. Copying always takes all of it.
const PREVIEW: usize = 20_000;

#[derive(Default)]
pub struct Clips {
    pub query: String,
    pub selected: Option<EntryId>,
    /// The list scrolls to it.
    reveal: bool,
    /// The filter result, rebuilt only when the query or the history changes.
    found: Vec<Arc<Item>>,
    found_for: Option<(String, u64)>,
}

impl Clips {
    fn filter(&mut self, all: &[Arc<Item>], version: u64) {
        let query = self.query.trim().to_lowercase();
        let key = (query, version);
        if self.found_for.as_ref() == Some(&key) {
            return;
        }
        let matches = |item: &&Arc<Item>| key.0.is_empty() || contains(item, &key.0);
        self.found = all.iter().filter(matches).cloned().collect();
        self.found_for = Some(key);
    }
}

fn contains(item: &Item, query: &str) -> bool {
    let inside = |text: &str| text.to_lowercase().contains(query);
    inside(item.machine.as_str())
        || match &item.event {
            Event::ClipText(text) => inside(text),
            Event::ClipFiles(files) => files.iter().any(|file| inside(&file.name)),
            _ => false,
        }
}

pub fn show(app: &mut App, ui: &mut Ui) {
    let version = app.model.history.version;
    app.clips.filter(&app.model.sorted.clips, version);
    let found = app.clips.found.len() as u64;
    let more = if app.model.history.has_older() {
        "+"
    } else {
        ""
    };
    let about = if app.clips.query.trim().is_empty() {
        format!("{}{more}", text::plural(found, "item", "items"))
    } else {
        format!("{}{more}", text::plural(found, "match", "matches"))
    };
    super::header(app, ui, "Clipboard", &about, |_, _| {});
    super::parts(app, ui);
    super::pasting::show(app, ui);
    let field = kit::controls(ui, |ui| {
        kit::right(ui, |ui| {
            let mut share = Button::new("Share files").icon(icons::PAPERCLIP);
            if theme::is_narrow(ui.ctx()) {
                share = share.icon_only().tip("Share files");
            }
            if ui.add(share.blocked(app.model.blocked())).clicked() {
                app.overlay = Some(Overlay::Files(FilePicker::share(ui.ctx())));
            }
            Field::new("clipboard search", "Search text, file names and machines")
                .icon(icons::MAGNIFYING_GLASS)
                .show(ui, &mut app.clips.query)
        })
    });
    app.asked
        .searches(ui, &field, app.clips.query.chars().count());
    // Enter takes the focus from the field in the same frame.
    let entered = field.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
    if entered {
        field.request_focus();
    }
    keys(app, ui, field.has_focus(), entered);

    // A search covers everything, and a short list is filled up.
    let wanting = !app.clips.query.trim().is_empty() || found < 30;
    if wanting && app.model.history.has_older() {
        messages::load_older(app);
    }
    if app.clips.found.is_empty() {
        none(app, ui);
        return;
    }
    let known = |id| app.clips.found.iter().any(|item| item.id == id);
    if !app.clips.selected.is_some_and(known) {
        app.clips.selected = app.clips.found.first().map(|item| item.id);
    }
    let whole = ui.available_rect_before_wrap();
    let (mut first, mut second) = (whole, whole);
    if whole.width() >= SPLIT {
        first.set_width((whole.width() - BETWEEN) / 2.0);
        second.min.x = first.max.x + BETWEEN;
        second.max.y -= 16.0;
    } else {
        let height = (whole.height() * 0.5).min(260.0);
        second.max.y -= 12.0;
        second.min.y = second.max.y - height;
        first.max.y = second.min.y - 12.0;
    }
    let down = Layout::top_down(Align::Min);
    let part = |place, name: &str| {
        let part = egui::UiBuilder::new().id_salt(name).max_rect(place);
        part.layout(down)
    };
    ui.scope_builder(part(first, "clips"), |ui| {
        kit::marks::within(ui, kit::marks::Place::List, |ui| list(app, ui));
    });
    ui.scope_builder(part(second, "clip"), |ui| preview(app, ui));
}

fn none(app: &App, ui: &mut Ui) {
    let history = &app.model.history;
    if !history.loaded {
        kit::loading(ui, "Loading the clipboard history");
    } else if history.has_older() && history.failure.is_none() {
        kit::loading(ui, "Searching older items");
    } else if app.clips.query.trim().is_empty() {
        kit::empty(
            ui,
            icons::CLIPBOARD_TEXT,
            "Nothing on the shared clipboard yet",
            &how_to_share(app),
        );
    } else {
        kit::empty(
            ui,
            icons::MAGNIFYING_GLASS,
            "Nothing matches",
            "Try fewer or other words. The search covers text, file names and machine names.",
        );
    }
}

/// With the keys of this machine, which can be others than the guide names.
fn how_to_share(app: &App) -> String {
    let how = match app.options.hotkeys.first() {
        Some((keys, _)) => format!("press {keys}"),
        None => "run `murmur copy` in a terminal".into(),
    };
    format!(
        "Copy something. Then {how} to send it to all your machines. It stays here, and you can \
         copy it again."
    )
}

fn list(app: &mut App, ui: &mut Ui) {
    let count = app.clips.found.len();
    let now = text::now();
    let mut chosen = None;
    ui.spacing_mut().item_spacing.y = 2.0;
    let found = &app.clips.found;
    let wanted = app.clips.selected.filter(|_| app.clips.reveal);
    let reveal = wanted.and_then(|id| found.iter().position(|item| item.id == id));
    // If the chosen one is out of sight, Tab stops at the first that is not.
    let drawn = Id::unique("drawn clips");
    let seen: std::ops::Range<usize> = ui.data(|data| data.get_temp(drawn)).unwrap_or(0..count);
    let chosen_at = found
        .iter()
        .position(|one| Some(one.id) == app.clips.selected);
    let stop = chosen_at
        .filter(|at| seen.contains(at))
        .unwrap_or(seen.start);
    let range = kit::rows(ui, "clips", (LINE, count), reveal, |ui, index| {
        let item = &found[index];
        let name = summary(item);
        let line = Row {
            id: Id::unique(("clip", item.id)),
            height: LINE,
            selected: app.clips.selected == Some(item.id),
            bleed: 0.0,
            name: &name,
        };
        let contents = |ui: &mut Ui| one(app, ui, item, &name, now);
        let response = kit::row_of_many(ui, &line, index == stop, contents);
        if response.clicked() || response.gained_focus() {
            chosen = Some(item.id);
        }
    });
    ui.data_mut(|data| data.insert_temp(drawn, range.clone()));
    app.clips.reveal = false;
    if let Some(id) = chosen {
        app.clips.selected = Some(id);
    }
    if range.end + 20 >= count && app.model.history.has_older() {
        messages::load_older(app);
    }
}

fn one(app: &App, ui: &mut Ui, item: &Item, name: &str, now: u64) {
    let glyph = match &item.event {
        Event::ClipFiles(_) => icons::FILES,
        _ => icons::TEXT_T,
    };
    let shown = match &item.event {
        Event::ClipFiles(files) => {
            let space = Vec2::splat(LINE - 14.0);
            let first = files.first();
            first.and_then(|file| app.loaded.file(ui, file, space))
        }
        _ => None,
    };
    if shown.is_none() {
        kit::icon(ui, glyph, theme::ICON_LIST, Tone::Plain);
    }
    ui.with_layout(Layout::top_down(Align::Min), |ui| {
        ui.spacing_mut().item_spacing.y = 1.0;
        ui.add_space(7.0);
        kit::text(ui, name, theme::regular(theme::BODY), None);
        let when = text::when(item.timestamp.millis, now);
        kit::faint(ui, format!("{} · {when}", item.machine));
    });
}

fn summary(item: &Item) -> String {
    match &item.event {
        Event::ClipText(text) => match text::one_line(text, 120) {
            line if line.is_empty() => "(only spaces)".into(),
            line => line,
        },
        Event::ClipFiles(files) => match files.as_slice() {
            [] => "(no files)".into(),
            [one] => text::one_line(&one.name, 120),
            [first, rest @ ..] => {
                format!(
                    "{} and {} more",
                    text::one_line(&first.name, 100),
                    rest.len()
                )
            }
        },
        _ => String::new(),
    }
}

/// While searching, the arrow keys move the selection and Enter copies it.
fn keys(app: &mut App, ui: &Ui, in_search: bool, entered: bool) {
    let copy = ui.input(|input| {
        input
            .events
            .iter()
            .any(|event| matches!(event, egui::Event::Copy))
    });
    if app.overlay.is_none() && copy && !app.typing {
        copy_selected(app, ui);
    }
    if !in_search || app.overlay.is_some() {
        return;
    }
    let pressed = |key| ui.input_mut(|input| input.consume_key(Modifiers::NONE, key));
    let by = i64::from(pressed(Key::ArrowDown)) - i64::from(pressed(Key::ArrowUp));
    if by != 0 {
        let found = &app.clips.found;
        let now = found
            .iter()
            .position(|item| Some(item.id) == app.clips.selected);
        let next = now.map_or(0, |now| now as i64 + by).max(0) as usize;
        if let Some(item) = found.get(next) {
            app.clips.selected = Some(item.id);
            app.clips.reveal = true;
        }
    }
    if entered {
        copy_selected(app, ui);
    }
}

fn selected(app: &App) -> Option<Arc<Item>> {
    let id = app.clips.selected?;
    app.clips.found.iter().find(|item| item.id == id).cloned()
}

fn copy_selected(app: &mut App, ui: &Ui) {
    if let Some(item) = selected(app)
        && let Event::ClipText(text) = &item.event
    {
        // The copy is exact: only what is shown is cleaned.
        ui.ctx().copy_text(text.clone());
        app.notices.done("Copied to your clipboard".into(), None);
    }
}

fn preview(app: &mut App, ui: &mut Ui) {
    let Some(item) = selected(app) else {
        return;
    };
    kit::block(ui, |ui| {
        ui.set_min_height(ui.available_height());
        let time = item.timestamp.millis;
        match &item.event {
            Event::ClipText(content) => {
                kit::controls(ui, |ui| {
                    let copy = Button::new("Copy").icon(icons::COPY).primary();
                    if ui
                        .add(copy.tip("Ctrl+C, or Enter while searching"))
                        .clicked()
                    {
                        copy_selected(app, ui);
                    }
                    kit::faint(ui, format!("From {}, {}", item.machine, text::exact(time)));
                });
                let (shown, cut) = text::excerpt(content, PREVIEW);
                let color = Palette::of(ui).text;
                ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                    let body = RichText::new(shown)
                        .monospace()
                        .line_height(Some(theme::MONO_LINE))
                        .color(color);
                    ui.add(Label::new(body).wrap().selectable(true));
                    if cut {
                        kit::note(ui, "Only the start is shown. Copy takes the whole text.");
                    }
                });
            }
            Event::ClipFiles(files) => {
                kit::faint(ui, format!("From {}, {}", item.machine, text::exact(time)));
                let folder = crate::action::show_path(&app.save_folder());
                kit::faint(ui, format!("Saved files go to {folder}"));
                ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                    for (index, file) in files.iter().enumerate() {
                        ui.push_id(index, |ui| {
                            kit::controls(ui, |ui| {
                                kit::icon(ui, icons::FILE, theme::ICON_LIST, Tone::Plain);
                                kit::right(ui, |ui| {
                                    let save = Button::new("Save").icon(icons::DOWNLOAD_SIMPLE);
                                    let save = save.blocked(app.model.blocked());
                                    if ui.add(save).clicked() {
                                        messages::save(app, file);
                                    }
                                    let line = look::attachment(file);
                                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                        kit::text(ui, &line, theme::regular(theme::BODY), None)
                                            .on_hover_text(&line);
                                    });
                                });
                            });
                            let space = Vec2::new(ui.available_width(), 480.0);
                            app.loaded.file(ui, file, space);
                        });
                    }
                });
            }
            _ => {}
        }
    });
}
