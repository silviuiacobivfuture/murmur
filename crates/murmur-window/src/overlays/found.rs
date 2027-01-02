//! What the palette can find, and a line for each of it.

use eframe::egui::{Align, Color32, Id, Layout as Lay, Ui};
use murmur_core::{Label, Recipient};
use murmur_proto::RoomInfo;

use super::finder::{ROUTER, layout_words};
use crate::{
    actions::Deed,
    app::{App, View},
    icons,
    kit::{self, Row, row},
    look, people,
    prefs::Layout,
    text::one_line,
    theme::{self, Tone},
    views::all_rooms,
    whose::Named,
};

const LINE: f32 = 48.0;

#[derive(Clone)]
pub enum Found {
    View(View),
    Recipient(Recipient),
    Room(RoomInfo),
    Machine(Label),
    /// Something to do.
    Deed(&'static Deed),
    /// Looks for these words in everything.
    Words(String),
    /// murmur finds out who gets it.
    Router,
    /// The layout that is not open now.
    Layout(Layout),
    /// The shared clipboard, for files.
    Clipboard,
}

/// One line of the list, with the keys that do the same.
pub fn line(
    app: &App,
    ui: &mut Ui,
    target: &Found,
    index: usize,
    selected: bool,
) -> eframe::egui::Response {
    let (glyph, tone, name, about) = match target {
        Found::View(view) => (
            view.icon(),
            Tone::Plain,
            view.name().to_owned(),
            "View".into(),
        ),
        Found::Layout(layout) => {
            let (name, about) = layout_words(*layout);
            (icons::STACK, Tone::Plain, name.to_owned(), about.to_owned())
        }
        Found::Router => (
            icons::TREE_STRUCTURE,
            Tone::Accent,
            ROUTER.0.to_owned(),
            ROUTER.1.to_owned(),
        ),
        Found::Room(room) => {
            let about = people::mark(room);
            let about = about.unwrap_or_else(|| all_rooms::machines(room.machines, room.online));
            let name = room.name.to_string();
            (icons::STACK, Tone::Plain, name, format!("Room, {about}"))
        }
        Found::Machine(name) => {
            let machines = app.model.status.iter().flat_map(|status| &status.machines);
            let machine = machines.into_iter().find(|one| one.name == *name);
            let online = machine.is_some_and(|machine| machine.online);
            let state = if online { "online" } else { "offline" };
            let glyph = kit::machine_icon(machine.is_some_and(|machine| machine.is_this));
            let about = format!("Machine, {state}");
            (glyph, Tone::Plain, name.to_string(), about)
        }
        Found::Words(words) => (
            icons::MAGNIFYING_GLASS,
            Tone::Accent,
            format!("Look for “{}”", one_line(words, 40)),
            "In messages, tasks and files".into(),
        ),
        Found::Deed(deed) => (deed.icon, Tone::Accent, deed.name.to_owned(), String::new()),
        Found::Clipboard => (
            icons::CLIPBOARD_TEXT,
            Tone::Plain,
            "Shared clipboard".to_owned(),
            "Every machine in the room can then save them".into(),
        ),
        Found::Recipient(to @ Recipient::Group(name)) => {
            let about = app.model.about_group(name);
            (icons::USERS_THREE, Tone::Plain, to.to_string(), about)
        }
        Found::Recipient(to @ Recipient::Agent(address)) => match app.model.agent(address) {
            Some((machine, agent)) => {
                let state = look::agent_of(machine, agent);
                let of = people::of(people::other(machine));
                let about = format!("{of} · {}", state.word);
                let about = about.trim_start_matches([' ', '·']).to_owned();
                (state.icon, state.tone, app.model.title(address), about)
            }
            None => (
                icons::ROBOT,
                Tone::Plain,
                to.to_string(),
                "Not in the list of agents".into(),
            ),
        },
    };
    let named = match target {
        Found::Recipient(Recipient::Agent(who)) if app.model.agent(who).is_some() => {
            app.model.named_fully(who)
        }
        _ => Named {
            title: name.clone(),
            place: None,
        },
    };
    let label = match target {
        Found::Recipient(Recipient::Agent(who)) => format!("{name}, {who}, {about}"),
        _ if about.is_empty() => name.clone(),
        _ => format!("{name}, {about}"),
    };
    let line = Row {
        id: Id::unique(("found", index)),
        height: theme::pressable(ui, LINE - ui.spacing().item_spacing.y),
        selected,
        bleed: 0.0,
        name: &label,
    };
    row(ui, &line, |ui| {
        match target {
            Found::Recipient(with) => {
                let whose = app.model.look_with(with).whose;
                kit::who_icon(ui, whose, theme::ICON_LIST)
            }
            _ => kit::icon(ui, glyph, theme::ICON_LIST, tone),
        };
        let font = theme::medium(theme::BODY);
        // What is said about it stays in the line, and the title gives way.
        let after = ui.painter().layout_no_wrap(
            about.clone(),
            theme::regular(theme::SMALL),
            Color32::WHITE,
        );
        let after = after.size().x + ui.spacing().item_spacing.x;
        let width = match target {
            // Its name says more than what is said about it.
            Found::Router | Found::Deed(_) | Found::Words(_) => ui.available_width(),
            _ => (ui.available_width() - after).max(0.0),
        };
        ui.scope(|ui| {
            ui.set_max_width(width);
            kit::agent_name(ui, &named, font, "");
        });
        let key = match target {
            _ if theme::is_small(ui) => None,
            _ if selected => Some("Enter".to_owned()),
            Found::Deed(deed) => {
                let has_letters = app.prefs.has_letters();
                let mut keys = deed.keys.split(' ').filter(|key| !key.is_empty());
                keys.find(|key| has_letters || key.chars().count() > 1)
                    .map(super::help::label)
            }
            _ => None,
        };
        let Some(key) = key else {
            kit::faint(ui, about);
            return;
        };
        kit::right(ui, |ui| {
            kit::keys(ui, &key);
            let across = Lay::left_to_right(Align::Center);
            ui.with_layout(across, |ui| kit::faint(ui, about));
        });
    })
}
