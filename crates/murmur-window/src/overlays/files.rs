//! Chooses files to attach, or a folder to save to, with the keyboard or mouse.

use std::{
    path::{Path, PathBuf},
    sync::mpsc::{Receiver, channel},
};

use eframe::egui::{self, Id, Key, Modifiers, ScrollArea, Ui};
use murmur_core::{Label, Recipient};
use murmur_proto::Request;

use super::{Next, Overlay, arrows, focus_once, template_file::TemplateFile};
use crate::{
    action::{Action, show_path},
    app::App,
    icons,
    kit::{self, Button, Field, Row, icon_button, row},
    names::Renames,
    text,
    theme::{self, Tone},
};

const LINE: f32 = 34.0;
/// Bounds the work for huge folders. Typing narrows the list down.
const MAX_ENTRIES: usize = 10_000;

enum Purpose {
    Attach(Recipient),
    /// To the message for another person.
    Person(Label),
    /// To the message without an address.
    Unaddressed,
    /// On the clipboard of the room.
    Share,
    SaveFolder,
    /// One for rooms, which is shown before it is kept.
    Template,
}

struct Entry {
    name: String,
    path: PathBuf,
    folder: bool,
    size: u64,
}

type Listing = Result<Vec<Entry>, String>;

pub struct FilePicker {
    purpose: Purpose,
    folder: PathBuf,
    filter: String,
    selected: usize,
    focused: bool,
    /// Folders are read on another thread, because a disk or network can be slow.
    reading: Option<Receiver<Listing>>,
    listing: Listing,
}

impl FilePicker {
    pub fn attach(to: Recipient, ctx: &egui::Context) -> Self {
        let home = std::env::home_dir().unwrap_or_else(|| PathBuf::from("/"));
        Self::new(Purpose::Attach(to), home, ctx)
    }

    pub fn person(to: Label, ctx: &egui::Context) -> Self {
        let home = std::env::home_dir().unwrap_or_else(|| PathBuf::from("/"));
        Self::new(Purpose::Person(to), home, ctx)
    }

    pub fn unaddressed(ctx: &egui::Context) -> Self {
        let home = std::env::home_dir().unwrap_or_else(|| PathBuf::from("/"));
        Self::new(Purpose::Unaddressed, home, ctx)
    }

    pub fn is_part_of_message(&self) -> bool {
        matches!(self.purpose, Purpose::Unaddressed)
    }

    pub fn share(ctx: &egui::Context) -> Self {
        let home = std::env::home_dir().unwrap_or_else(|| PathBuf::from("/"));
        Self::new(Purpose::Share, home, ctx)
    }

    /// Begins where files are saved, since somebody sent it.
    pub fn template(start: PathBuf, ctx: &egui::Context) -> Self {
        Self::new(Purpose::Template, start, ctx)
    }

    pub fn folder(start: PathBuf, ctx: &egui::Context) -> Self {
        Self::new(Purpose::SaveFolder, start, ctx)
    }

    fn new(purpose: Purpose, folder: PathBuf, ctx: &egui::Context) -> Self {
        let mut picker = Self {
            purpose,
            folder: PathBuf::new(),
            filter: String::new(),
            selected: 0,
            focused: false,
            reading: None,
            listing: Ok(Vec::new()),
        };
        picker.open(folder, ctx);
        picker
    }

    pub fn renamed(&mut self, renames: &Renames) {
        if let Purpose::Attach(to) = &mut self.purpose {
            *to = renames.recipient(to);
        }
    }

    fn open(&mut self, folder: PathBuf, ctx: &egui::Context) {
        self.folder = folder.clone();
        self.filter.clear();
        self.selected = 0;
        let (sender, receiver) = channel();
        let ctx = ctx.clone();
        let started = std::thread::Builder::new().spawn(move || {
            // Fails only if the dialog was closed meanwhile.
            let _ = sender.send(read(&folder));
            ctx.request_repaint();
        });
        match started {
            Ok(_) => self.reading = Some(receiver),
            Err(error) => self.listing = Err(error.to_string()),
        }
    }

    pub fn show(&mut self, app: &mut App, ui: &mut Ui) -> Next {
        if let Some(listing) = self.reading.as_ref().and_then(|r| r.try_recv().ok()) {
            self.listing = listing;
            self.reading = None;
        }
        let (title, hint) = match &self.purpose {
            Purpose::Attach(to) => (
                format!("Attach files for {}", app.model.words_of(to)),
                "Type a name, or a path that starts with / or ~",
            ),
            Purpose::Person(to) => (
                format!("Attach files for {to}"),
                "Type a name, or a path that starts with / or ~",
            ),
            Purpose::Unaddressed => (
                "Attach files".to_owned(),
                "Type a name, or a path that starts with / or ~",
            ),
            Purpose::Share => (
                "Put a file on the shared clipboard".to_owned(),
                "Type a name, or a path that starts with / or ~",
            ),
            Purpose::Template => (
                "Add a template from a file".to_owned(),
                "Type a name, or a path that starts with / or ~",
            ),
            Purpose::SaveFolder => (
                "Save files to".to_owned(),
                "Type a folder name, or a path that starts with / or ~",
            ),
        };
        if super::title(ui, &title) {
            return Next::Close;
        }
        let up = self.path_line(ui);
        let field = Field::new("file filter", hint)
            .icon(icons::MAGNIFYING_GLASS)
            .show(ui, &mut self.filter);
        focus_once(&mut self.focused, &field);
        if field.changed() {
            self.selected = 0;
        }
        self.typed_path(ui.ctx());
        let erase = ui.input(|input| input.key_pressed(Key::Backspace)) && !field.changed();
        if (up || (erase && self.filter.is_empty()))
            && let Some(parent) = self.folder.parent()
        {
            self.open(parent.to_owned(), ui.ctx());
        }
        let done = ui.input_mut(|input| input.consume_key(Modifiers::COMMAND, Key::Enter));
        let chosen = self.entries(ui);
        self.finish(app, ui, chosen, done)
    }

    fn path_line(&self, ui: &mut Ui) -> bool {
        kit::controls(ui, |ui| {
            let up = icon_button(ui, icons::ARROW_UP, "Parent folder (Backspace)").clicked();
            kit::icon(ui, icons::FOLDER, theme::ICON, Tone::Plain);
            kit::text(
                ui,
                show_path(&self.folder),
                theme::medium(theme::BODY),
                None,
            );
            up
        })
    }

    /// A typed path is followed as soon as it names a folder.
    fn typed_path(&mut self, ctx: &egui::Context) {
        let typed = self.filter.trim();
        if !typed.ends_with('/') {
            return;
        }
        let path = match typed.strip_prefix("~/") {
            Some(rest) => std::env::home_dir().unwrap_or_default().join(rest),
            None if Path::new(typed).is_absolute() => typed.into(),
            None => self.folder.join(typed),
        };
        self.open(path, ctx);
    }

    fn visible(&self) -> Vec<&Entry> {
        let filter = self.filter.trim().to_lowercase();
        let files = !matches!(self.purpose, Purpose::SaveFolder);
        let entries = self.listing.iter().flatten();
        entries
            .filter(|entry| files || entry.folder)
            .filter(|entry| filter.starts_with('.') || !entry.name.starts_with('.'))
            .filter(|entry| entry.name.to_lowercase().contains(&filter))
            .collect()
    }

    fn entries(&mut self, ui: &mut Ui) -> Option<(PathBuf, bool)> {
        let mut selected = self.selected;
        let visible = self.visible();
        let moved = arrows(ui, &mut selected, visible.len());
        let enter = ui.input(super::is_entered);
        let mut chosen = enter
            .then(|| {
                visible
                    .get(selected)
                    .map(|entry| (entry.path.clone(), entry.folder))
            })
            .flatten();
        let tallest = (ui.ctx().content_rect().height() - 280.0).clamp(80.0, 320.0);
        ui.spacing_mut().item_spacing.y = 2.0;
        let gap = ui.spacing().item_spacing.y;
        let height = theme::pressable(ui, LINE);
        let mut area = ScrollArea::vertical()
            .id_salt(&self.folder)
            .max_height(tallest);
        if moved {
            let line = height + gap;
            area = area.vertical_scroll_offset((selected as f32 * line - tallest / 2.0).max(0.0));
        }
        match &self.listing {
            _ if self.reading.is_some() => {
                kit::note(ui, "Reading the folder");
            }
            Err(error) => {
                kit::text(
                    ui,
                    "This folder cannot be read",
                    theme::medium(theme::BODY),
                    Some(Tone::Bad),
                );
                kit::note(
                    ui,
                    format!("{error}. Go to the parent folder or type another path."),
                );
            }
            Ok(_) if visible.is_empty() => {
                kit::note(
                    ui,
                    "Nothing here matches. Backspace goes to the parent folder.",
                );
            }
            Ok(_) => {
                area.show_rows(ui, height, visible.len(), |ui, range| {
                    for index in range {
                        let entry = visible[index];
                        let line = Row {
                            id: Id::unique(("entry", index)),
                            height,
                            selected: index == selected,
                            bleed: 0.0,
                            name: &entry.name,
                        };
                        let response = row(ui, &line, |ui| {
                            let glyph = if entry.folder {
                                icons::FOLDER
                            } else {
                                icons::FILE
                            };
                            kit::icon(ui, glyph, theme::ICON_LIST, Tone::Plain);
                            kit::right(ui, |ui| {
                                if !entry.folder {
                                    kit::faint(ui, text::size(entry.size));
                                }
                                let rest = egui::Layout::left_to_right(egui::Align::Center);
                                ui.with_layout(rest, |ui| {
                                    kit::text(ui, &entry.name, theme::regular(theme::BODY), None);
                                });
                            });
                        });
                        if response.clicked() {
                            chosen = Some((entry.path.clone(), entry.folder));
                        }
                    }
                });
            }
        }
        self.selected = selected;
        chosen
    }

    fn finish(
        &mut self,
        app: &mut App,
        ui: &mut Ui,
        chosen: Option<(PathBuf, bool)>,
        done: bool,
    ) -> Next {
        if let Some((path, folder)) = chosen {
            if folder {
                self.open(path, ui.ctx());
            } else {
                match &self.purpose {
                    Purpose::Attach(to) => app.attach(to.clone(), vec![path]),
                    Purpose::Person(to) => app.attach_person(to.clone(), vec![path]),
                    Purpose::Unaddressed => app.write_unaddressed(vec![path], ""),
                    Purpose::Share => {
                        let files = vec![path];
                        app.act(Action::ShareFiles(1), Request::CopyFiles { files });
                    }
                    Purpose::Template => {
                        let file = TemplateFile::read(path, ui.ctx());
                        app.overlay = Some(Overlay::Template(Box::new(file)));
                    }
                    Purpose::SaveFolder => return Next::Stay,
                }
                return Next::Close;
            }
        }
        let hint = match self.purpose {
            Purpose::Attach(_) | Purpose::Person(_) | Purpose::Unaddressed => {
                "Enter opens a folder or attaches a file. You can also drop files here."
            }
            Purpose::Share => "Every machine in the room can then save it.",
            Purpose::Template => "You see all that is in it before it is saved.",
            Purpose::SaveFolder => "",
        };
        if !hint.is_empty() {
            kit::faint(ui, hint);
            return Next::Stay;
        }
        let mut next = Next::Stay;
        kit::controls(ui, |ui| {
            kit::right(ui, |ui| {
                let blocked = self
                    .listing
                    .is_err()
                    .then_some("This folder cannot be read");
                let use_it = Button::new("Use this folder").primary().tip("Ctrl+Enter");
                if ui.add(use_it.blocked(blocked)).clicked() || (done && blocked.is_none()) {
                    app.prefs.folder = Some(self.folder.clone());
                    app.save_prefs();
                    next = Next::Close;
                }
            });
        });
        next
    }
}

fn read(folder: &Path) -> Listing {
    let mut entries: Vec<_> = std::fs::read_dir(folder)
        .map_err(|error| error.to_string())?
        .filter_map(Result::ok)
        .take(MAX_ENTRIES)
        .filter_map(|entry| {
            let path = entry.path();
            // Follows links, so that a linked folder can be opened.
            let about = std::fs::metadata(&path).ok()?;
            Some(Entry {
                name: text::one_line(&entry.file_name().to_string_lossy(), 200),
                path,
                folder: about.is_dir(),
                size: about.len(),
            })
        })
        .collect();
    entries.sort_by_cached_key(|entry| (!entry.folder, entry.name.to_lowercase()));
    Ok(entries)
}
