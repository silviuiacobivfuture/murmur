//! The files of a message that is not sent yet, each as a card that says what it is and
//! whether it can be sent.

use std::path::{Path, PathBuf};

use eframe::egui::{
    Align, Id, Image, Layout, Rect, ScrollArea, Ui, Vec2, load::SizedTexture, pos2,
};

use murmur_core::Recipient;

use super::talk::{Draft, Note};
use crate::{
    app::App,
    given::{Fact, Given, Kind, Problem},
    icons,
    kit::{self, Button, icon_button},
    text,
    theme::{self, Tone},
    viewer::Goal,
};

const PICTURE: f32 = 44.0;
/// Three cards, and the start of the next one.
const TALLEST: f32 = 224.0;
/// With more of them, a line above says how many.
const FEW: usize = 3;

/// The files of the message to somebody, and what became of the last paste.
pub fn files(app: &mut App, ui: &mut Ui, draft: &mut Draft, to: &Recipient) {
    if let Some(file) = show(&app.given, ui, draft) {
        app.view_given(&draft.files, &file, Goal::Message(to.clone()));
    }
}

/// Returns the file that the Human wants to see.
pub fn show(given: &Given, ui: &mut Ui, draft: &mut Draft) -> Option<PathBuf> {
    let mut opened = None;
    let mut removed = None;
    let files = draft.files.iter();
    let facts: Vec<_> = files.map(|file| given.fact(ui.ctx(), file)).collect();
    if draft.files.len() > FEW && above(ui, &facts, draft.sending) {
        for file in std::mem::take(&mut draft.files) {
            given.drop_file(&file);
        }
        draft.note = None;
    }
    if !draft.files.is_empty() {
        let area = ScrollArea::vertical().id_salt("given").max_height(TALLEST);
        area.show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for (index, (file, fact)) in draft.files.iter().zip(&facts).enumerate() {
                match card(ui, index, file, fact.as_ref(), draft.sending) {
                    Some(Wish::Open) => opened = Some(file.clone()),
                    Some(Wish::Remove) => removed = Some(index),
                    None => {}
                }
            }
        });
    }
    if let Some(index) = removed {
        given.drop_file(&draft.files.remove(index));
        draft.note = None;
    }
    note(given, ui, draft);
    opened
}

/// How many there are. Returns whether all of them go.
fn above(ui: &mut Ui, facts: &[Option<Fact>], sending: bool) -> bool {
    let size = facts.iter().flatten().map(|fact| fact.size).sum();
    let count = text::plural(facts.len() as u64, "file", "files");
    kit::small_controls(ui, |ui| {
        kit::faint(ui, format!("{count}, {}", text::size(size)));
        kit::right(ui, |ui| {
            let button = Button::new("Remove all").small();
            let button = button.blocked(sending.then_some("It is being sent"));
            ui.add(button).clicked()
        })
    })
}

enum Wish {
    Open,
    Remove,
}

fn name_of(file: &Path) -> String {
    let name = file.file_name().unwrap_or(file.as_os_str());
    text::one_line(&name.to_string_lossy(), 120)
}

fn card(
    ui: &mut Ui,
    index: usize,
    file: &Path,
    fact: Option<&Fact>,
    sending: bool,
) -> Option<Wish> {
    let name = name_of(file);
    let problem = fact.and_then(|fact| fact.problem);
    let (about, tone) = match (fact, problem) {
        (_, Some(problem)) if problem.stops() => (problem.words().into(), Tone::Bad),
        (_, Some(problem)) => (problem.words().into(), Tone::Warn),
        (Some(fact), None) => (fact.about(), Tone::Plain),
        (None, None) => ("Looking at it".into(), Tone::Plain),
    };
    let mut wish = None;
    kit::line(ui, PICTURE + 20.0, |ui| {
        kit::right(ui, |ui| {
            let remove = format!("Remove {name}");
            let blocked = sending.then_some("It is being sent");
            if kit::icon_button_if(ui, icons::X, &remove, blocked).clicked() {
                wish = Some(Wish::Remove);
            }
            ui.add_space(4.0);
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                // What goes beyond the contents stays in the field.
                ui.add_space(8.0);
                let named = format!("Open {name}. {about}");
                let row = kit::CardRow {
                    id: Id::unique(("given", index)),
                    height: PICTURE,
                    name: &named,
                    blocked: problem
                        .is_some_and(Problem::stops)
                        .then_some("It cannot be opened"),
                };
                let pressed = row.show(ui, |ui| {
                    picture(ui, fact, tone);
                    ui.add_space(4.0);
                    words(ui, &name, &about, tone);
                });
                if pressed.clicked() {
                    wish = Some(Wish::Open);
                }
            });
        });
    });
    wish
}

fn picture(ui: &mut Ui, fact: Option<&Fact>, tone: Tone) {
    let size = Vec2::splat(PICTURE);
    let glyph = match fact.map(|fact| &fact.kind) {
        Some(Kind::Picture(Some(copies))) => {
            // Its middle, as a square.
            let shape = copies.small.resolution_vec2();
            let part = Vec2::splat(shape.min_elem()) / shape / 2.0;
            let middle = pos2(0.5, 0.5);
            let copy = Image::from_texture(SizedTexture::new(copies.small.id(), size))
                .uv(Rect::from_min_max(middle - part, middle + part))
                .corner_radius(8);
            ui.add(copy.fit_to_exact_size(size));
            return;
        }
        Some(_) if tone != Tone::Plain => icons::WARNING_CIRCLE,
        Some(Kind::Picture(None)) => icons::IMAGE,
        Some(Kind::Text(_)) => icons::TEXT_T,
        Some(Kind::Folder) => icons::FOLDER,
        Some(Kind::Other) | None => icons::FILE,
    };
    ui.allocate_ui_with_layout(
        size,
        Layout::centered_and_justified(eframe::egui::Direction::TopDown),
        |ui| {
            ui.set_min_size(size);
            kit::icon(ui, glyph, 24.0, tone);
        },
    );
}

fn words(ui: &mut Ui, name: &str, about: &str, tone: Tone) {
    let size = Vec2::new(ui.available_width(), PICTURE);
    ui.allocate_ui_with_layout(size, Layout::top_down(Align::Min), |ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.add_space(2.0);
        kit::text(ui, name, theme::medium(theme::BODY), None);
        match tone {
            Tone::Plain => kit::faint(ui, about),
            tone => kit::text(ui, about, theme::regular(theme::SMALL), Some(tone)),
        };
    });
}

/// What became of the last paste.
fn note(given: &Given, ui: &mut Ui, draft: &mut Draft) {
    let Some(note) = draft.note.clone() else {
        return;
    };
    let words: String = match &note {
        Note::Already(1) => "This file is already attached".into(),
        Note::Already(count) => format!("{count} files were already attached"),
        Note::LeftOut(1) => "A message can have 256 files. 1 was left out".into(),
        Note::LeftOut(count) => format!("A message can have 256 files. {count} were left out"),
        Note::Nothing => "There is nothing on the clipboard that can be attached".into(),
        Note::Long(_) => "Your text is long, so it is attached as a file".into(),
        Note::Fixed => "The files of a sent message stay as they are".into(),
    };
    let tone = match note {
        Note::LeftOut(_) | Note::Nothing | Note::Fixed => Tone::Warn,
        Note::Already(_) | Note::Long(_) => Tone::Plain,
    };
    let (mut is_back, mut is_read) = (false, false);
    // Beside two buttons there is no room for the words on a narrow window.
    let is_above = ui.available_width() < 480.0 && matches!(note, Note::Long(Some(_)));
    if is_above {
        kit::note(ui, words.as_str());
    }
    kit::small_controls(ui, |ui| {
        kit::right(ui, |ui| {
            is_read = icon_button(ui, icons::X, "Close this note").clicked();
            if let Note::Long(Some(_)) = &note {
                is_back = ui
                    .add(Button::new("Put it in the message").small())
                    .clicked();
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                if !is_above {
                    kit::text(ui, words, theme::regular(theme::SMALL), Some(tone));
                }
            });
        });
    });
    if let (true, Note::Long(Some(path))) = (is_back, &note)
        && let Ok(written) = std::fs::read_to_string(path)
    {
        draft.files.retain(|file| file != path);
        given.drop_file(path);
        draft.text.push_str(&written);
        is_read = true;
    }
    if is_read {
        draft.note = None;
    }
}
