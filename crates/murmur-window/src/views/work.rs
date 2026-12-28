//! What an agent did, newest at the end, with everything to open.

use eframe::egui::Ui;
use murmur_core::Recipient;

use crate::{
    app::{App, View},
    kit::Button,
};

/// A place holder until the work is shown here. The messages are the way on.
pub fn show(app: &mut App, ui: &mut Ui) {
    let Some(agent) = app.talk.worker.clone() else {
        return;
    };
    let title = app.model.title(&agent);
    super::header(ui, &title, &agent.to_string(), |_| {});
    let messages = Button::new("Messages")
        .icon(View::Messages.icon())
        .primary();
    if ui.add(messages).clicked() {
        app.open(Recipient::Agent(agent));
    }
}
