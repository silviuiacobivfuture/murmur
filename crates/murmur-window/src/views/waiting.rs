//! The question whether a message may be delivered, wherever it is answered.

use eframe::egui::Ui;
use murmur_proto::{Item, Message, Request};

use crate::{
    action::Action,
    app::App,
    icons,
    kit::{self, Button},
    outbox::Change,
    people, text,
};

/// Answers in the room that the message belongs to.
pub fn decide(app: &mut App, room: &str, item: &Item, message: &Message, allow: bool) {
    let from = writer(app, room, item, message);
    let key = (room.to_owned(), Some(item.id));
    let note = app.inbox.notes.get(&key).map(|note| note.trim().to_owned());
    app.act_in(
        room,
        Action::Change(Change::Decide {
            message: item.id,
            machine: message.machine,
            allow,
            from,
        }),
        Request::Decide {
            message: item.id,
            allow,
            note: note.unwrap_or_default(),
        },
    );
}

/// What the sender told the Human about a message.
pub fn context(ui: &mut Ui, item: &Item) {
    if let Some(given) = &item.reason {
        reason(ui, "Why", &given.why);
        reason(ui, "Then", &given.next);
    }
}

pub fn reason(ui: &mut Ui, name: &str, said: &str) {
    let said = text::clean(said);
    if said.trim().is_empty() {
        return;
    }
    kit::labelled(ui, name, |ui| {
        kit::note(ui, said.trim());
    });
}

/// The Human's answer, while it is on its way to the other machine.
pub fn given(app: &App, room: &str, item: &Item) -> Option<bool> {
    let elsewhere = app.inbox.given(&(room.to_owned(), Some(item.id)));
    app.model.outbox.answer(item.id).or(elsewhere)
}

pub fn is_answering(app: &App, room: &str, item: &Item) -> bool {
    let pending = |action: &Action| matches!(action, Action::Change(Change::Decide { message, .. }) if *message == item.id);
    given(app, room, item).is_some() || app.is_pending_in(room, pending)
}

/// Who wrote it, in a sentence.
pub fn writer(app: &App, room: &str, item: &Item, message: &Message) -> String {
    let human = people::author(item);
    match app.names_in(room).author(item, message) {
        Some(address) => {
            let named = app.words_in(room, &address);
            format!("{named}{}", people::of(human.as_deref()))
        }
        None => human.unwrap_or_else(|| format!("the Human on {}", item.machine)),
    }
}

/// Returns the answer if one of the buttons was pressed.
pub fn buttons(ui: &mut Ui, blocked: Option<&str>) -> Option<bool> {
    let allow = Button::new("Allow").icon(icons::CHECK).primary();
    let allow = ui.add(allow.blocked(blocked)).clicked();
    let deny = Button::new("Deny").icon(icons::X).danger();
    let deny = ui.add(deny.blocked(blocked)).clicked();
    (allow || deny).then_some(allow)
}
