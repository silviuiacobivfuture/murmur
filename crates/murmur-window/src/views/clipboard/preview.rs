//! The chosen clip: a text, or its parts, which go one by one if it was copied last.

use eframe::egui::{Label, RichText, ScrollArea, Ui, Vec2};
use murmur_proto::{Attachment, ClipAsk, Event, Item, Request};

use super::{PREVIEW, copy_selected, selected};
use crate::{
    app::App,
    icons,
    kit::{self, Button},
    text,
    theme::{self, Palette},
    views::{file_line, messages},
    ways::Way,
};

/// What the next paste gives. Older clips are only kept.
fn is_last(app: &App, item: &Item) -> bool {
    let mut own = app.model.sorted.clips.iter();
    let last = own.find(|one| one.other_human.is_none());
    last.is_some_and(|last| last.id == item.id)
}

fn clear(app: &mut App, ui: &mut Ui) {
    let clear = Button::new("Clear").icon(icons::TRASH);
    let clear = clear.tip("Empty the shared clipboard. The history stays");
    if ui.add(clear.blocked(app.model.blocked())).clicked() {
        app.act(Way::Uncopy(None).into(), Request::Clip(ClipAsk::Clear));
    }
}

pub(super) fn preview(app: &mut App, ui: &mut Ui) {
    let Some(item) = selected(app) else {
        return;
    };
    let is_last = is_last(app, &item);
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
                    if is_last {
                        clear(app, ui);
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
                let from = format!("From {}, {}", item.machine, text::exact(time));
                if files.is_empty() {
                    kit::faint(ui, from);
                    kit::note(ui, "The shared clipboard was cleared here.");
                    return;
                }
                if is_last {
                    kit::controls(ui, |ui| {
                        clear(app, ui);
                        kit::faint(ui, from);
                    });
                    let count = Attachment::counted(files);
                    kit::faint(ui, format!("The next paste gives {count}"));
                } else {
                    kit::faint(ui, from);
                }
                let folder = crate::action::show_path(&app.save_folder());
                kit::faint(ui, format!("Saved files go to {folder}"));
                ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                    for (index, file) in files.iter().enumerate() {
                        ui.push_id(index, |ui| {
                            let space = Vec2::new(ui.available_width(), 480.0);
                            match file_line::show_part(app, ui, file, space, is_last) {
                                Some(file_line::Wish::Open) => app.view_files(files, index, None),
                                Some(file_line::Wish::Save) => messages::save(app, file),
                                Some(file_line::Wish::Remove) => {
                                    let way = Way::Uncopy(Some(text::one_line(file.title(), 80)));
                                    let hash = file.hash;
                                    let remove = Request::Clip(ClipAsk::Remove { hash });
                                    app.act(way.into(), remove);
                                }
                                None => {}
                            }
                        });
                    }
                });
            }
            _ => {}
        }
    });
}
