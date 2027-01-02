//! Above the field for a message: what the message answers, or that it is changed.

use eframe::egui::{self, Ui};
use murmur_proto::EntryId;

use super::{message_head::writer, talk::Draft};
use crate::{
    app::App,
    icons,
    kit::{self, icon_button},
    looks::Who,
    text,
    theme::{self, Tone},
    threads,
};

/// Who wrote a message, if it is still known.
fn written_by(app: &App, id: EntryId) -> Option<(Who, String)> {
    let item = threads::as_message(app.model.history.get(id)?);
    let author = app.model.names.author(&item, threads::message(&item)?);
    let who = app.model.look_of_writer(&item, author.as_ref());
    Some((who, writer(app, &item, author.as_ref())))
}

/// The message that this one answers.
pub fn replying(app: &App, ui: &mut Ui, draft: &mut Draft) {
    if let Some((id, start)) = draft.reply.clone() {
        kit::controls(ui, |ui| {
            kit::icon(
                ui,
                icons::ARROW_BEND_UP_LEFT,
                theme::ICON_SMALL,
                Tone::Accent,
            );
            kit::right(ui, |ui| {
                if icon_button(ui, icons::X, "Do not reply to this message").clicked() {
                    draft.reply = None;
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    let Some((who, name)) = written_by(app, id) else {
                        return kit::faint(ui, format!("Reply to: {start}"));
                    };
                    kit::faint(ui, "Reply to");
                    kit::who_mark(ui, who.whose, &text::one_line(&name, 40));
                    kit::faint(ui, start)
                });
            });
        });
    }
}

/// The message that gets other words. Returns whether it stays as it is.
pub fn editing(ui: &mut Ui, draft: &Draft) -> bool {
    let Some(edit) = &draft.edit else {
        return false;
    };
    let words = match edit.files {
        0 => "Change your message",
        1 => "Change your message. Its file stays",
        _ => "Change your message. Its files stay",
    };
    kit::controls(ui, |ui| {
        kit::icon(ui, icons::PENCIL_SIMPLE, theme::ICON, Tone::Accent);
        kit::right(ui, |ui| {
            let leave = icon_button(ui, icons::X, "Leave the message as it is").clicked();
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                kit::faint(ui, words);
            });
            leave
        })
    })
}
