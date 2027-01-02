//! The same search in the other rooms of the Human: how much there is in each, and one
//! press that opens the room with what was found.

use eframe::egui::{Align, Id, Layout, Ui};
use murmur_proto::Findings;

use crate::{
    app::App,
    control, icons,
    kit::{self, Row},
    seek::{Elsewhere, Part},
    text::{clean, plural},
    theme::{self, Tone},
};

/// Whether all rooms are looked at. Only offered if there are others.
pub fn scope(app: &mut App, ui: &mut Ui) {
    if app.rooms().len() > 1 {
        let options = [(false, "This room"), (true, "All rooms")];
        if let Some(is_on) = kit::segmented(ui, &options, Some(app.seek.in_all)) {
            app.seek.in_all = is_on;
        }
    }
}

/// What there is in one room, in a few words.
fn found(one: Option<&Elsewhere>) -> String {
    match one {
        None | Some(Elsewhere::Asked) => "Looking".into(),
        Some(Elsewhere::Failed(failure)) if failure.code == control::LOCKED => {
            "It is locked. Open it to enter its PIN.".into()
        }
        Some(Elsewhere::Failed(failure)) => {
            format!("{}. {}", clean(&failure.message), clean(&failure.fix))
        }
        Some(Elsewhere::Found(Findings { items, tasks, next })) => {
            let mut parts = Vec::new();
            if !tasks.is_empty() {
                parts.push(plural(tasks.len() as u64, "task", "tasks"));
            }
            if !items.is_empty() {
                let (one, many) = ("message, text or file", "messages, texts and files");
                parts.push(plural(items.len() as u64, one, many));
            }
            let said = match parts.is_empty() {
                true => "Nothing was found".into(),
                false => parts.join(" and "),
            };
            let more = match next {
                Some(_) => " There may be more further back.",
                None => "",
            };
            format!("{said}.{more}")
        }
    }
}

pub fn show(app: &mut App, ui: &mut Ui) {
    if !app.seek.in_all || app.seek.is_short() {
        return;
    }
    app.look_elsewhere();
    let here = app.here();
    let all = app.rooms().iter().filter(|room| room.id != here);
    let all: Vec<_> = all
        .map(|room| {
            let said = found(app.seek.elsewhere(&room.id));
            (room.id.clone(), room.name.to_string(), said)
        })
        .collect();
    if all.is_empty() {
        return;
    }
    kit::section_title(ui, "In your other rooms", |_| {});
    let mut chosen = None;
    for (id, name, said) in all {
        let line = Row {
            id: Id::unique(("found in", &id)),
            height: 52.0,
            selected: false,
            bleed: kit::PADDING,
            name: &format!("{name}, {said}"),
        };
        let response = kit::row(ui, &line, |ui| {
            kit::icon(ui, icons::STACK, theme::ICON_LIST, Tone::Plain);
            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.add_space((ui.available_height() - 38.0) / 2.0);
                kit::text(ui, &name, theme::medium(theme::BODY), None);
                let small = theme::regular(theme::SMALL);
                kit::text(ui, &said, small, Some(Tone::Plain));
            });
        });
        if response.clicked() {
            chosen = Some(id);
        }
    }
    if let Some(id) = chosen {
        let words = app.seek.words().to_owned();
        app.switch(ui.ctx(), &id);
        app.open_seek(Some(words), Part::Find);
    }
    ui.add_space(super::APART);
}
