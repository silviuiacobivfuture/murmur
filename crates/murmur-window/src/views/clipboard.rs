//! Everything that was put on the shared clipboard.

use std::sync::Arc;

use eframe::egui::{
    self, Align, Id, Key, Label, Layout, Modifiers, Panel, RichText, ScrollArea, Ui, Vec2,
};
use murmur_proto::{EntryId, Event, Item};

use super::messages;
use crate::{
    app::App,
    icons,
    kit::{self, Button, Field, Row, row},
    look, text,
    theme::{self, Palette, Tone},
};

const SPLIT: f32 = 620.0;
const LINE: f32 = 52.0;
/// Longer texts are cut in the preview. Copying always takes all of it.
const PREVIEW: usize = 20_000;

#[derive(Default)]
pub struct Clips {
    pub query: String,
    pub selected: Option<EntryId>,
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
    super::header(ui, "Clipboard", &about, |_| {});
    super::parts(app, ui);
    super::pasting::show(app, ui);
    let field = Field::new("clipboard search", "Search text, file names and machines")
        .icon(icons::MAGNIFYING_GLASS)
        .show(ui, &mut app.clips.query);
    if app.overlay.is_none() && ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::F)) {
        field.request_focus();
    }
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
    let width = ui.available_width();
    let margin = egui::Frame::new();
    if width >= SPLIT {
        Panel::right("clip")
            .resizable(false)
            .show_separator_line(false)
            .exact_size(width * 0.46)
            .frame(margin.inner_margin(egui::Margin {
                left: 12,
                right: 6,
                ..Default::default()
            }))
            .show(ui, |ui| preview(app, ui));
    } else {
        Panel::bottom("clip")
            .resizable(false)
            .show_separator_line(false)
            .exact_size((ui.available_height() * 0.5).min(260.0))
            .frame(margin.inner_margin(egui::Margin {
                top: 8,
                right: 6,
                ..Default::default()
            }))
            .show(ui, |ui| preview(app, ui));
    }
    list(app, ui);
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
            "Copy something and press Ctrl+Alt+Shift+C to send it to all your machines. It then \
             stays here to copy again.",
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

fn list(app: &mut App, ui: &mut Ui) {
    let count = app.clips.found.len();
    let now = text::now();
    let mut chosen = None;
    let mut at_end = false;
    ui.spacing_mut().item_spacing.y = 2.0;
    ScrollArea::vertical()
        .auto_shrink(false)
        .show_rows(ui, LINE, count, |ui, range| {
            at_end = range.end + 20 >= count;
            for item in &app.clips.found[range] {
                let name = summary(item);
                let line = Row {
                    id: Id::unique(("clip", item.id)),
                    height: LINE,
                    selected: app.clips.selected == Some(item.id),
                    bleed: 0.0,
                    name: &name,
                };
                let response = row(ui, &line, |ui| {
                    let glyph = match &item.event {
                        Event::ClipFiles(_) => icons::FILES,
                        _ => icons::TEXT_T,
                    };
                    let shown = match &item.event {
                        Event::ClipFiles(files) => {
                            let room = Vec2::splat(LINE - 14.0);
                            files
                                .first()
                                .and_then(|file| app.loaded.file(ui, file, room))
                        }
                        _ => None,
                    };
                    if shown.is_none() {
                        kit::icon(ui, glyph, theme::ICON_LIST, Tone::Plain);
                    }
                    ui.with_layout(Layout::top_down(Align::Min), |ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.add_space(7.0);
                        kit::text(ui, &name, theme::regular(theme::BODY), None);
                        let when = text::when(item.timestamp.millis, now);
                        kit::faint(ui, format!("{} · {when}", item.machine));
                    });
                });
                if response.clicked() || response.gained_focus() {
                    chosen = Some(item.id);
                }
            }
        });
    if let Some(id) = chosen {
        app.clips.selected = Some(id);
    }
    if at_end && app.model.history.has_older() {
        messages::load_older(app);
    }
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
    kit::card(ui, |ui| {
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
                    let body = RichText::new(shown).monospace().color(color);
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
                            kit::divider(ui);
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
                            let room = Vec2::new(ui.available_width(), 480.0);
                            app.loaded.file(ui, file, room);
                        });
                    }
                });
            }
            _ => {}
        }
    });
}
