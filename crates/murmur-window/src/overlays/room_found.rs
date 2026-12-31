//! The rooms that other machines of the Human are in, to choose one to join.

use eframe::egui::{Id, Ui};

use super::room::RoomEdit;
use crate::{
    icons,
    kit::{self, Button, Row, row},
    text,
    theme::{self, Tone},
};

impl RoomEdit {
    pub(super) fn rooms(&mut self, ui: &mut Ui) {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            let Some(found) = &self.found else {
                kit::faint(ui, "Looking on your other machines");
                return;
            };
            if found.is_empty() {
                kit::note(
                    ui,
                    "murmur found no other room. The machine of that room must be on, and in \
                     the same tailnet.",
                );
            }
            for (index, room) in found.iter().enumerate() {
                let is_chosen = self.address.trim().is_empty() && index == self.chosen;
                let line = Row {
                    id: Id::unique(("found room", room.id)),
                    height: 44.0,
                    selected: is_chosen,
                    bleed: 0.0,
                    name: &format!("{} on {}", room.name, room.machine),
                };
                let pressed = row(ui, &line, |ui| {
                    kit::icon(ui, icons::STACK, theme::ICON_LIST, Tone::Plain);
                    kit::text(ui, room.name.as_str(), theme::medium(theme::BODY), None);
                    kit::faint(ui, format!("on {}", room.machine));
                });
                if pressed.clicked() {
                    self.chosen = index;
                    self.address.clear();
                }
            }
            if self.silent > 0 {
                let count = text::plural(self.silent as u64, "machine", "machines");
                kit::note(
                    ui,
                    format!(
                        "{count} did not answer. Turn on the one with your room, then look again."
                    ),
                );
            }
            let again = Button::new("Look again").icon(icons::ARROWS_CLOCKWISE);
            if ui.add(again.small()).clicked() {
                (self.asked, self.found, self.failure) = (false, None, None);
            }
        });
    }
}
