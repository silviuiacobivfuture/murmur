//! What the Human says about a no. The agent that asked gets it.

use eframe::egui::Ui;
use murmur_proto::ChangeInfo;

use crate::{app::App, kit::Field};

pub fn note_field(app: &mut App, ui: &mut Ui, room: &str, info: &ChangeInfo) {
    let key = (room.to_owned(), Some(info.id));
    let mut note = app.inbox.notes.remove(&key).unwrap_or_default();
    let hint = "If no (optional): why not, or what to do instead";
    Field::new(("note", room, info.id), hint).show(ui, &mut note);
    if !note.is_empty() {
        app.inbox.notes.insert(key, note);
    }
}
