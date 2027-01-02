//! Where the Human writes to a person. It looks like the field for agents, with another
//! sign and colour, and without what only agents have: names, permissions, other words.

use eframe::egui::{Id, Key, Margin, Modifiers, ScrollArea, Ui};
use murmur_core::Label;
use murmur_proto::{HumanInfo, PeopleAsk, Request};

use super::state;
use crate::{
    app::App,
    icons,
    kit::{self, Button, icon_button},
    looks::Whose,
    overlays::{Overlay, files::FilePicker},
    persons::Meeting,
    theme::{self, Palette},
    viewer::Goal,
    views::{
        given_cards, pasted,
        shared::chat::{Field, TALLEST},
        talk::Draft,
    },
};

fn cannot_send(app: &App, draft: &Draft) -> Option<&'static str> {
    if draft.sending {
        return Some("It is being sent");
    }
    if draft.is_empty() {
        return Some("Write something or attach a file first");
    }
    app.given.blocked(&draft.files).or(app.model.blocked())
}

pub fn show(app: &mut App, ui: &mut Ui, human: &HumanInfo, name: &Label) {
    let who = (app.here(), name.clone());
    let id = Id::unique(("person composer", name));
    let mut draft = app.persons.drafts.remove(&who).unwrap_or_default();
    // While it is being sent, the field cannot have the keys.
    if app.overlay.is_none() && !draft.sending && std::mem::take(&mut app.persons.focus) {
        ui.memory_mut(|memory| memory.request_focus(id));
    }
    let focused = ui.memory(|memory| memory.has_focus(id));
    let mut send = false;
    if focused && app.overlay.is_none() {
        pasted::take(app, ui, &mut draft);
        send = ui.input_mut(|input| {
            input.modifiers.is_none() && input.consume_key(Modifiers::NONE, Key::Enter)
        });
    }
    let hint = format!("Write to {name}, a person");
    let field = Field {
        id,
        hint: &hint,
        name: &hint,
        whose: Whose::Guest,
        enabled: !draft.sending,
    };
    let rows = if theme::is_small(ui) { 1 } else { 2 };
    // The ring is outside of what the panel shows.
    ui.set_clip_rect(ui.clip_rect().expand(2.0));
    let entry = kit::entry(ui, focused).corner_radius(theme::ROUND);
    let entry = entry.fill(Palette::of(ui).card).inner_margin(Margin {
        left: 14,
        right: 10,
        top: 10,
        bottom: 8,
    });
    let drawn = entry.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 6.0;
        reply(ui, &mut draft);
        let changed = ScrollArea::vertical()
            .max_height(TALLEST)
            .show(ui, |ui| field.show(ui, &mut draft.text, rows));
        if changed.inner {
            draft.note = None;
        }
        if let Some(file) = given_cards::show(&app.given, ui, &mut draft) {
            app.view_given(&draft.files, &file, Goal::Person(name.clone()));
        }
        kit::small_controls(ui, |ui| {
            let attach = Button::new("Attach files").icon(icons::PAPERCLIP).small();
            let attach = attach.icon_only().tip("Attach files");
            let sending = draft.sending.then_some("It is being sent");
            if ui.add(attach.blocked(sending)).clicked() {
                let picker = FilePicker::person(name.clone(), ui.ctx());
                app.overlay = Some(Overlay::Files(picker));
            }
            kit::right(ui, |ui| {
                let label = if draft.sending { "Sending" } else { "Send" };
                let button = Button::new(label).icon(icons::PAPER_PLANE_RIGHT).primary();
                let button = match theme::is_small(ui) {
                    true => button.round(),
                    false => button.small(),
                };
                let button = button.tip("Enter").blocked(cannot_send(app, &draft));
                send |= ui.add(button).clicked();
                let now = state(app, human);
                let words = match now.word {
                    "Online" => format!("Only {name} gets it"),
                    _ => now.about.into(),
                };
                kit::faint(ui, words);
            });
        });
    });
    if !focused {
        kit::who_ring(ui, drawn.response.rect, theme::ROUND, Whose::Guest);
    }
    if send && cannot_send(app, &draft).is_none() {
        let request = Request::People(PeopleAsk::Write {
            to: name.clone(),
            text: draft.text.trim_end().to_owned(),
            files: draft.files.clone(),
            reply_to: draft.reply.as_ref().map(|(id, _)| *id),
        });
        draft.sending = app.act(Meeting::Write(name.clone()).into(), request);
        app.persons.focus = true;
    }
    if !draft.is_unused() {
        app.persons.drafts.insert(who, draft);
    }
}

fn reply(ui: &mut Ui, draft: &mut Draft) {
    let Some((_, start)) = &draft.reply else {
        return;
    };
    let words = format!("Reply to: {start}");
    let is_over = kit::small_controls(ui, |ui| {
        kit::right(ui, |ui| {
            let over = icon_button(ui, icons::X, "Do not reply to this message");
            let across = eframe::egui::Layout::left_to_right(eframe::egui::Align::Center);
            ui.with_layout(across, |ui| kit::faint(ui, words));
            over.clicked()
        })
    });
    if is_over {
        draft.reply = None;
    }
}
