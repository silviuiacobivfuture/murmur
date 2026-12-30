//! All rooms of this machine, to create, join and open them. Only the one that
//! is shown is known in full, so opening one shows it.

use eframe::egui::{Align, Id, Layout, Ui};
use murmur_proto::{RoomInfo, Status};

use super::{home, room_page};
use crate::{
    app::App,
    icons,
    kit::{self, Button},
    overlays::room::What,
    people, text,
    theme::{self, Palette, Tone},
};

pub fn show(app: &mut App, ui: &mut Ui) {
    let Some(status) = app.model.status.clone() else {
        return;
    };
    if app.managing.is_open() {
        return room_page::show(app, ui, &status);
    }
    let small = theme::is_small(ui);
    let about = match small {
        true => "",
        false => "A room connects your machines and their agents",
    };
    super::header(app, ui, "Rooms", about, |app, ui| {
        edit_buttons(app, ui, small)
    });
    let mut opened = None;
    kit::column(ui, "rooms", theme::WIDEST, |ui| {
        ui.spacing_mut().item_spacing.y = 12.0;
        // The status names no room if there is only one.
        let mut rooms = status.rooms.clone();
        if rooms.is_empty() {
            rooms.extend(room_of(&status));
        }
        for room in &rooms {
            if card(app, ui, room, rooms.len() > 1) {
                opened = Some(room.id.clone());
            }
        }
        kit::note(
            ui,
            "Most people need one room. Make another one to keep work apart, or to work with a \
             colleague.",
        );
        ui.add_space(home::AFTER);
    });
    if let Some(room) = opened {
        app.open_room(ui.ctx(), &room);
    }
}

/// From the right end.
fn edit_buttons(app: &mut App, ui: &mut Ui, icon_only: bool) {
    let blocked = app.model.blocked();
    let mut new = Button::new("New room").icon(icons::PLUS).primary();
    let mut join = Button::new("Join a room").icon(icons::SIGN_IN);
    if icon_only {
        new = new.icon_only().tip("New room");
        join = join.icon_only().tip("Join a room");
    }
    if ui.add(new.blocked(blocked)).clicked() {
        app.edit_room(What::Create);
    }
    if ui.add(join.blocked(blocked)).clicked() {
        app.edit_room(What::Join);
    }
}

/// Where this machine is in no room yet.
pub fn begin(app: &mut App, ui: &mut Ui) {
    let blocked = app.model.blocked();
    ui.vertical_centered(|ui| {
        let create = Button::new("Create a room").primary().blocked(blocked);
        if ui.add(create).clicked() {
            app.edit_room(What::Create);
        }
        if ui
            .add(Button::new("Join a room").blocked(blocked))
            .clicked()
        {
            app.edit_room(What::Join);
        }
        super::places::accept(app, ui);
    });
}

fn room_of(status: &Status) -> Option<RoomInfo> {
    let name = status.room.clone()?;
    let machines = &status.machines;
    let agents = machines.iter().filter(|machine| machine.is_this);
    let agents = agents.flat_map(|machine| &machine.agents);
    Some(RoomInfo {
        id: String::new(),
        name,
        agents: agents.map(|agent| agent.name.clone()).collect(),
        machines: machines.len(),
        online: machines.iter().filter(|machine| machine.online).count(),
        waiting: 0,
        is_shown: true,
        is_own: true,
        owner: None,
        has_page: false,
        pin_set: Some(status.pin_set),
        is_ready: Some(status.settings.lacks.is_empty()),
    })
}

/// How many machines are in a room.
pub fn online(room: &RoomInfo) -> String {
    let machines = text::plural(room.machines as u64, "machine", "machines");
    format!("{machines}, {} online", room.online)
}

fn card(app: &App, ui: &mut Ui, room: &RoomInfo, is_one_of_many: bool) -> bool {
    let mark = people::mark(room);
    let names: Vec<_> = room.agents.iter().map(|name| name.as_str()).collect();
    let agents = match names.is_empty() {
        true => "No agents of this machine".into(),
        false => format!("Agents here: {}", text::one_line(&names.join(", "), 120)),
    };
    let about = format!("{} · {agents}", online(room));
    let whose = mark.as_deref().unwrap_or("yours");
    let small = theme::is_small(ui);
    let line = kit::CardRow {
        id: Id::unique(("room", &room.id)),
        height: if small { 60.0 } else { 42.0 },
        name: &format!("Open {}, {whose}, {about}", room.name),
        blocked: app.cannot_go(&room.id),
    };
    let pressed = line.show(ui, |ui| {
        let glyph = match mark {
            Some(_) => Palette::of(ui).guest,
            None => Palette::of(ui).soft,
        };
        kit::text_in(ui, icons::STACK, theme::icon(theme::ICON_CARD), glyph);
        kit::right(ui, |ui| {
            if !small {
                if room.is_shown && is_one_of_many {
                    kit::badge(ui, icons::CHECK, "Shown", Tone::Good);
                }
                if let Some(has_pin) = room.pin_set {
                    let (glyph, word) = match has_pin {
                        true => (icons::LOCK, "PIN"),
                        false => (icons::LOCK_OPEN, "No PIN"),
                    };
                    kit::badge(ui, glyph, word, Tone::Plain);
                }
            }
            if room.is_ready == Some(false) {
                kit::badge(ui, icons::CROWN, "Not ready", Tone::Warn);
            }
            if room.waiting > 0 {
                let waiting = format!("{} waiting", room.waiting);
                kit::badge(ui, icons::BELL_RINGING, &waiting, Tone::Warn);
            }
            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                kit::line(ui, 22.0, |ui| {
                    kit::heading(ui, room.name.as_str());
                    match &mark {
                        Some(mark) => {
                            let guest = Palette::of(ui).guest;
                            kit::text_in(ui, mark, theme::medium(theme::SMALL), guest)
                        }
                        None => kit::faint(ui, "yours"),
                    };
                });
                let font = theme::regular(theme::SMALL);
                // Beside each other there is no room for the names.
                let lines = match small {
                    true => vec![online(room), agents],
                    false => vec![about],
                };
                for line in lines {
                    kit::text(ui, line, font.clone(), Some(Tone::Plain));
                }
            });
        });
    });
    pressed.clicked()
}
