//! One picture of a message, as large as there is room.

use eframe::egui::{Ui, Vec2};
use murmur_proto::Attachment;

use super::{Next, title};
use crate::{
    app::App,
    icons,
    kit::{self, Button},
    text,
    views::messages,
};

pub fn show(app: &mut App, ui: &mut Ui, file: &Attachment) -> Next {
    if title(ui, &text::one_line(&file.name, 120)) {
        return Next::Close;
    }
    kit::faint(ui, text::size(file.size));
    let space = Vec2::new(
        ui.available_width(),
        (ui.available_height() - 90.0).max(120.0),
    );
    ui.vertical_centered(|ui| {
        if app.loaded.file(ui, file, space).is_none() {
            kit::note(
                ui,
                "This picture cannot be shown now. Its machine may be away. Save it instead, or \
                 try again later.",
            );
        }
    });
    let save = Button::new("Save").icon(icons::DOWNLOAD_SIMPLE).primary();
    let is_saved = kit::controls(ui, |ui| {
        kit::right(ui, |ui| ui.add(save.blocked(app.model.blocked())).clicked())
    });
    if !is_saved {
        return Next::Stay;
    }
    messages::save(app, file);
    Next::Close
}
