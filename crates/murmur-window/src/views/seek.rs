//! Search over everything: agents, rooms and machines at once, and tasks, messages and
//! files as the daemon finds them.

mod past;
mod rooms;
mod words;

use std::sync::Arc;

use eframe::egui::{Id, Key, Ui, vec2};
use murmur_core::Recipient;
use murmur_proto::{Attachment, Event, Item};

use self::words::{around, has_all};
use super::{message_head, messages, tasks};
use crate::{
    app::{App, View},
    icons,
    kit::{self, Button, Field, Tall, icon_button},
    looks::Whose,
    overlays::{
        self,
        finder::Finder,
        found::{self, Found},
    },
    seek::Part,
    text::{self, one_line, plain_line},
    theme::{self, Tone},
    threads,
};

const MOST_NAMES: usize = 6;
const APART: f32 = 16.0;

pub fn show(app: &mut App, ui: &mut Ui) {
    app.tend_seek();
    let title = match app.seek.part {
        Part::Find => "Search",
        Part::Past => "History",
    };
    kit::line(ui, 44.0, |ui| {
        if icon_button(ui, icons::ARROW_LEFT, "Back (Esc)").clicked() {
            app.go_back();
        }
        kit::text(ui, title, theme::bold(theme::PAGE), None);
    });
    let parts = [(Part::Find, "Search"), (Part::Past, "What was decided")];
    if let Some(part) = kit::segmented(ui, &parts, Some(app.seek.part)) {
        app.seek.part = part;
    }
    match app.seek.part {
        Part::Find => find(app, ui),
        Part::Past => past::show(app, ui),
    }
}

fn find(app: &mut App, ui: &mut Ui) {
    let field = Field::new("seek", "Words in messages, tasks and files")
        .icon(icons::MAGNIFYING_GLASS)
        .show(ui, &mut app.seek.text);
    if std::mem::take(&mut app.seek.focus) {
        field.request_focus();
    }
    if field.changed() {
        app.seek.typed();
    }
    let is_entered = field.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
    if is_entered && !app.seek.is_short() && app.model.is_online() {
        app.look_for(None);
    }
    rooms::scope(app, ui);
    app.look_when_typed(ui.ctx());
    let is_short = app.seek.is_short();
    let is_known = app.seek.looked == app.seek.words();
    let is_busy = !is_short && (app.seek.is_looking() || !is_known);
    let names = match is_short {
        true => Vec::new(),
        false => Finder::names(app, app.seek.words(), MOST_NAMES),
    };
    let is_found = !names.is_empty() || !app.seek.tasks.is_empty() || !app.seek.items.is_empty();
    let is_nothing = !is_short && !is_busy && app.seek.failure.is_none() && !is_found;
    let said = match (is_short, is_busy, app.seek.next) {
        (true, ..) => {
            let room = app
                .model
                .status
                .as_ref()
                .and_then(|status| status.room.clone());
            let place = match (app.seek.in_all && app.rooms().len() > 1, room) {
                (true, _) => "all of your rooms".into(),
                (_, Some(room)) => format!("the room {room}"),
                _ => "the room".to_owned(),
            };
            format!("Type at least two letters. This looks in {place}.")
        }
        (_, true, _) => "Looking".into(),
        _ if is_nothing => String::new(),
        (.., Some(_)) => "There may be more further back".into(),
        _ => "All of this room was looked at".into(),
    };
    kit::small(ui, said);
    if let Some(failure) = app.seek.failure.clone() {
        let title = "The search did not work";
        kit::text(ui, title, theme::bold(theme::BODY), None);
        overlays::failure_lines(ui, &failure);
        if ui.add(Button::new("Try again")).clicked() {
            app.look_for(None);
        }
    }
    rooms::show(app, ui);
    if is_nothing {
        return nothing(app, ui);
    }
    if is_short {
        return;
    }
    kit::column(ui, "seek", theme::WIDEST, |ui| {
        ui.spacing_mut().item_spacing.y = 8.0;
        found_names(app, ui, names);
        found_tasks(app, ui);
        found_items(app, ui);
        if let Some(next) = app.seek.next {
            let label = match is_busy {
                true => "Looking further back",
                false => "Look further back",
            };
            let busy = is_busy.then_some("It is looking");
            let button = Button::new(label).blocked(app.model.blocked().or(busy));
            if ui.add(button).clicked() {
                app.look_for(Some(next));
            }
        }
    });
}

fn nothing(app: &mut App, ui: &mut Ui) {
    let next = app.seek.next;
    let help = match next {
        Some(_) => "It may be further back.",
        None => "Try other words. All of your words have to be in it.",
    };
    kit::empty(ui, icons::MAGNIFYING_GLASS, "Nothing was found", help);
    if let Some(next) = next {
        ui.add_space(4.0);
        ui.vertical_centered(|ui| {
            if ui.add(Button::new("Look further back").primary()).clicked() {
                app.look_for(Some(next));
            }
        });
    }
}

fn found_names(app: &mut App, ui: &mut Ui, names: Vec<Found>) {
    if names.is_empty() {
        return;
    }
    kit::section_title(ui, "Agents, rooms and pages", |_| {});
    let mut chosen = None;
    for (index, target) in names.into_iter().enumerate() {
        if found::line(app, ui, &target, index, false).clicked() {
            chosen = Some(target);
        }
    }
    if let Some(target) = chosen {
        Finder::go_to().choose(app, ui.ctx(), target);
    }
    ui.add_space(APART);
}

fn found_tasks(app: &mut App, ui: &mut Ui) {
    let all = app.seek.tasks.clone();
    if all.is_empty() {
        return;
    }
    kit::section_title(ui, &format!("Tasks ({})", all.len()), |_| {});
    let room = app.here();
    for task in &all {
        tasks::line(app, ui, &room, task);
    }
    ui.add_space(APART);
}

fn files(item: &Item) -> &[Attachment] {
    match &item.event {
        Event::ClipFiles(files) => files,
        Event::Message(message) | Event::ToSubagent { message, .. } => &message.attachments,
        _ => &[],
    }
}

fn found_items(app: &mut App, ui: &mut Ui) {
    let words = app.seek.looked.clone();
    let items = app.seek.items.clone();
    let of = |item: &Arc<Item>| -> Vec<_> {
        let fitting = files(item)
            .iter()
            .filter(|file| has_all(&file.name, &words));
        fitting.map(|file| (item.clone(), file.clone())).collect()
    };
    let files: Vec<_> = items.iter().flat_map(of).collect();
    if !files.is_empty() {
        kit::section_title(ui, &format!("Files ({})", files.len()), |_| {});
        for (index, (item, file)) in files.iter().enumerate() {
            file_line(app, ui, item, file, index);
        }
        ui.add_space(APART);
    }
    let talks = items.iter().filter_map(|item| {
        let text = match &item.event {
            Event::ClipText(text) => text.clone(),
            _ => threads::message(&threads::as_message(item))?.text.clone(),
        };
        has_all(&text, &words).then(|| (item.clone(), text))
    });
    let talks: Vec<_> = talks.collect();
    if !talks.is_empty() {
        let so_far = if app.seek.next.is_some() {
            " so far"
        } else {
            ""
        };
        let title = format!("Messages and texts ({}{so_far})", talks.len());
        kit::section_title(ui, &title, |_| {});
        for (item, text) in &talks {
            talk_line(app, ui, item, text, &words);
        }
        ui.add_space(APART);
    }
}

/// What a line says about a message: who it is from, and to whom it went.
struct About {
    words: String,
    sides: Option<[(Whose, String); 2]>,
}

impl About {
    /// `before` and `after` go around it, such as the time.
    fn show(&self, ui: &mut Ui, before: &str, after: &str) {
        let Some([from, to]) = &self.sides else {
            kit::small(ui, format!("{before}{}{after}", self.words));
            return;
        };
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
            if !before.is_empty() {
                kit::faint(ui, before.trim_end());
            }
            kit::who_mark(ui, from.0, &from.1);
            kit::faint(ui, "to");
            kit::who_mark(ui, to.0, &to.1);
            kit::faint(ui, after.trim_start());
        });
    }
}

/// The conversation that a message belongs to, and who it is from and to.
fn place(app: &App, item: &Arc<Item>) -> (Option<Recipient>, About) {
    let shown = threads::as_message(item);
    let Some(message) = threads::message(&shown) else {
        let words = format!("Shared clipboard, from {}", item.machine);
        return (None, About { words, sides: None });
    };
    let names = &app.model.names;
    let to = names.receiver(message);
    let author = names.author(&shown, message);
    let from = (
        app.model.look_of_writer(&shown, author.as_ref()).whose,
        message_head::writer(app, &shown, author.as_ref()),
    );
    let about = |to: (Whose, String)| About {
        words: format!("{} to {}", from.1, to.1),
        sides: Some([from.clone(), to]),
    };
    if author.as_ref() == Some(&to) {
        let you = about((Whose::Me, "you".into()));
        return (Some(Recipient::Agent(to)), you);
    }
    let side = |with: &Recipient| (app.model.look_with(with).whose, app.model.title_of(with));
    match &message.group {
        Some(group) => {
            let group = Recipient::Group(group.clone());
            let words = about(side(&group));
            (Some(group), words)
        }
        None => {
            let words = about(side(&Recipient::Agent(to.clone())));
            (Some(Recipient::Agent(author.unwrap_or(to))), words)
        }
    }
}

fn open(app: &mut App, item: &Item, with: Option<Recipient>) {
    match with {
        Some(with) => {
            app.open(with);
            app.talk.seek = Some(item.id);
        }
        None => app.go(View::Clipboard),
    }
}

fn talk_line(app: &mut App, ui: &mut Ui, item: &Arc<Item>, text: &str, words: &str) {
    let (with, about) = place(app, item);
    let time = text::when(item.timestamp.millis, text::now());
    let glyph = match item.event {
        Event::ClipText(_) => icons::CLIPBOARD_TEXT,
        _ => icons::CHAT_TEXT,
    };
    let row = Tall {
        id: Id::unique(("found item", item.id)),
        name: &format!("{}, {}, {time}", plain_line(text, 100), about.words),
        glyph: Some((glyph, Tone::Plain)),
        leads: true,
    };
    let response = kit::tall_row(ui, &row, |ui| {
        around(ui, text, words);
        about.show(ui, "", &format!(" · {time}"));
    });
    if response.clicked() {
        open(app, item, with);
    }
}

fn file_line(app: &mut App, ui: &mut Ui, item: &Arc<Item>, file: &Attachment, index: usize) {
    let (with, about) = place(app, item);
    let time = text::when(item.timestamp.millis, text::now());
    let name = one_line(&file.name, 120);
    let row = Tall {
        id: Id::unique(("found file", item.id, index)),
        name: &format!("{name}, {}, {time}", about.words),
        glyph: Some((icons::FILE, Tone::Plain)),
        leads: false,
    };
    let mut is_saved = false;
    let response = kit::tall_row(ui, &row, |ui| {
        ui.horizontal_top(|ui| {
            let side = theme::control(ui) + 8.0;
            let width = ui.available_width() - side;
            ui.vertical(|ui| {
                ui.set_width(width);
                ui.spacing_mut().item_spacing.y = 2.0;
                kit::two_lines(ui, &name);
                let size = text::size(file.size);
                about.show(ui, &format!("{size} · "), &format!(" · {time}"));
            });
            let label = format!("Save {}", one_line(&file.name, 80));
            is_saved = icon_button(ui, icons::DOWNLOAD_SIMPLE, &label).clicked();
        });
    });
    if is_saved {
        messages::save(app, file);
    } else if response.clicked() {
        open(app, item, with);
    }
}
