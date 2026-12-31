//! The rooms of all machines of the Human, to choose those of this one.

use eframe::egui::Ui;
use murmur_proto::{RoomState, RoomThere};

use super::{super::focus_once, OwnSheet};
use crate::{
    app::App,
    icons,
    kit::{self, Button},
    text,
    theme::{self, Tone},
};

/// Whether it can still be chosen.
fn is_open(room: &RoomThere) -> bool {
    matches!(
        room.state,
        RoomState::Open | RoomState::Away | RoomState::Failed(_)
    )
}

impl OwnSheet {
    pub fn learn_rooms(&mut self, rooms: Vec<RoomThere>) {
        self.rooms = Some(rooms);
    }

    pub fn entered(&mut self, rooms: Vec<RoomThere>) {
        self.learn_rooms(rooms);
        self.wanted.clear();
        self.password.clear();
        (self.has_entered, self.waiting) = (true, false);
    }

    /// Or it is not known yet whether one is.
    pub(super) fn has_open(&self) -> bool {
        self.rooms
            .as_ref()
            .is_none_or(|rooms| rooms.iter().any(is_open))
    }

    pub(super) fn chooses(&mut self, app: &mut App, ui: &mut Ui) {
        let Some(rooms) = self.rooms.clone() else {
            kit::faint(ui, "Looking for your rooms");
            return;
        };
        match rooms.is_empty() {
            true => kit::note(ui, "Your other machines are in no room, or are off now."),
            false => kit::note(
                ui,
                "In a room, this machine gets its messages, and its agents can take part.",
            ),
        };
        for room in &rooms {
            self.line(ui, room);
        }
        let again = Button::new("Look again").icon(icons::ARROWS_CLOCKWISE);
        if ui.add(again.small()).clicked() {
            (self.rooms, self.failure) = (None, None);
            self.look(app);
        }
        if rooms.iter().any(is_open) {
            let field = self.secret(ui, ("password", "Murmur password"), None);
            focus_once(&mut self.focused, &field);
        }
    }

    fn line(&mut self, ui: &mut Ui, room: &RoomThere) {
        let machines: Vec<_> = room.machines.iter().map(|name| name.as_str()).collect();
        let on = machines.join(", ");
        let badge = |ui: &mut Ui, glyph, word: &str, tone| {
            kit::line(ui, theme::pressable(ui, 32.0), |ui| {
                kit::text(ui, room.name.as_str(), theme::medium(theme::BODY), None);
                kit::badge(ui, glyph, word, tone);
            });
        };
        match &room.state {
            RoomState::Here => badge(ui, icons::CHECK, "This machine is in it", Tone::Good),
            RoomState::Waits { until } => {
                badge(ui, icons::CLOCK, "Comes in by itself", Tone::Warn);
                let until = text::exact(*until);
                kit::note(
                    ui,
                    format!("Its machines are off now. murmur tries it until {until}."),
                );
            }
            RoomState::Open | RoomState::Away | RoomState::Failed(_) => {
                let mut is_wanted = self.wanted.contains(&room.id);
                let label = format!("{}, on {on}", room.name);
                if kit::check(ui, &mut is_wanted, &label).changed() {
                    match is_wanted {
                        true => self.wanted.insert(room.id),
                        false => self.wanted.remove(&room.id),
                    };
                }
            }
        }
        match &room.state {
            RoomState::Away => {
                kit::note(
                    ui,
                    "Its machines are off now. This one comes in once one of them is on, in the \
                     next 24 hours.",
                );
            }
            RoomState::Open if !room.is_own => {
                kit::note(ui, "Somebody invited you to it.");
            }
            RoomState::Failed(failure) => super::super::failure_lines(ui, failure),
            _ => {}
        }
    }
}
