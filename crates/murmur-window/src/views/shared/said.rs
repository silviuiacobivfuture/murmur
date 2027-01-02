//! What was said in a borrowed room, and its files, which can only be read.

use std::sync::Arc;

use eframe::egui::{Ui, vec2};
use murmur_core::{Address, Label};
use murmur_proto::{Item, Message};

use crate::{
    app::App,
    icons,
    kit::{self, Button},
    looks::{Who, Whose},
    people,
    share::{Borrowed, author},
    text,
    theme::{self, Palette, Tone},
    threads,
    views::{approvals, file_line, messages},
};

/// The most that a picture takes up.
const PICTURE: eframe::egui::Vec2 = vec2(420.0, 260.0);

/// Everybody there is somebody else. Only in the room that is shown is it known who leads.
pub fn look(app: &App, one: &Borrowed, who: &Address) -> Who {
    app.look_in(&one.room, who, Some(one.owner()))
}

fn look_of_writer(app: &App, one: &Borrowed, item: &Item, author: Option<&Address>) -> Who {
    match author {
        Some(author) => look(app, one, author),
        None if item.by_guest.is_some() => Whose::Shared.into(),
        None => Who::person(&one.owner()),
    }
}

/// Who wrote something, in the words of the guest.
pub fn writer(app: &App, one: &Borrowed, item: &Item, author: Option<&Address>) -> String {
    if let Some(author) = author {
        return author.to_string();
    }
    let owner = one.owner();
    if let Some(guest) = &item.by_guest {
        return match is_me(app, guest) {
            true => format!("You, for {owner}"),
            false => format!("{}, for {owner}", text::one_line(guest, 64)),
        };
    }
    people::author(item).unwrap_or(owner)
}

fn is_me(app: &App, name: &str) -> bool {
    let status = app.model.status.as_ref();
    let mut humans = status.into_iter().flat_map(|status| &status.humans);
    humans.any(|one| one.is_you && one.name.as_ref().is_some_and(|own| own.as_str() == name))
}

/// Whether this Human or an agent of theirs wrote it, and nobody of the owner.
pub fn is_own(app: &App, item: &Item) -> bool {
    let status = app.model.status.iter();
    let mut machines = status.flat_map(|status| &status.machines);
    let is_named = item.other_human.as_deref().or(item.by_guest.as_deref());
    is_named.is_some_and(|name| is_me(app, name))
        || machines.any(|one| one.id == item.id.author && !one.is_foreign)
}

/// One message. In the chat with an agent, `who` is that one.
pub fn line(app: &mut App, ui: &mut Ui, one: &Borrowed, item: &Arc<Item>, who: Option<&Address>) {
    let Some(message) = threads::message(item) else {
        return;
    };
    let author = author(item, message);
    let whose = look_of_writer(app, one, item, author.as_ref());
    let name = writer(app, one, item, author.as_ref());
    let is_told = author.as_ref() != Some(&message.to) && who != Some(&message.to);
    ui.push_id(("said", item.id), |ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            kit::who_icon(ui, whose.whose, theme::ICON);
            let color = whose.whose.color(&Palette::of(ui));
            kit::text_in(ui, name, theme::medium(theme::SMALL), color);
            if is_told {
                let font = theme::regular(theme::SMALL);
                kit::text(ui, format!("to {}", message.to), font, Some(Tone::Plain));
            }
            let time = item.timestamp.millis;
            kit::faint(ui, text::when(time, text::now())).on_hover_text(text::exact(time));
        });
        let key = (one.key.clone(), Some(item.id));
        approvals::said_by(app, ui, &key, message, whose.whose);
        files(app, ui, one, message);
    });
    ui.add_space(4.0);
}

/// They come through this machine, which fetches them from the owner's. A guest has no way
/// to send one back.
pub fn files(app: &mut App, ui: &mut Ui, one: &Borrowed, message: &Message) {
    let is_here = app.is_here(&one.room);
    for (index, file) in message.attachments.iter().enumerate() {
        if !is_here {
            let mut places = app.loaded.elsewhere.borrow_mut();
            places.insert(file.hash, one.room.clone());
        }
        let width = ui.available_width().min(PICTURE.x);
        let space = vec2(width, PICTURE.y);
        let wish = ui.push_id(("file", index), |ui| {
            ui.set_max_width(width);
            file_line::show(app, ui, file, space)
        });
        match wish.inner {
            Some(file_line::Wish::Open) => app.view_files(&message.attachments, index, None),
            Some(file_line::Wish::Save) => messages::save(app, file),
            Some(file_line::Wish::Remove) | None => {}
        }
    }
}

/// More of what is known, or the next page from the other machine. Returns whether more of
/// what is known is wanted.
pub fn older(
    app: &mut App,
    ui: &mut Ui,
    one: &Arc<Borrowed>,
    machine: Option<&Label>,
    has_more: bool,
) -> bool {
    if !has_more && !one.may_have_older(machine) {
        kit::faint(ui, "This is the beginning.");
        return false;
    }
    let loads = one
        .on(machine)
        .filter_map(|view| one.older.get(&view.machine));
    let loads: Vec<_> = loads.collect();
    let is_loading = loads.iter().any(|one| one.is_loading);
    let loading = is_loading.then(|| "Loading them".to_owned());
    let blocked = loading.or_else(|| app.not_now(one, machine));
    let blocked = blocked.filter(|_| !has_more);
    let button = Button::new("Show older messages").blocked(blocked.as_deref());
    let is_wanted = ui.add(button).clicked();
    if let Some(failure) = loads.iter().find_map(|one| one.failure.as_ref()) {
        let words = format!("They did not load: {}", text::clean(&failure.message));
        kit::sign(ui, icons::WARNING_CIRCLE, &words, Tone::Bad);
    }
    if is_wanted && !has_more {
        app.want_older_shared(&one.key, machine);
    }
    is_wanted && has_more
}
