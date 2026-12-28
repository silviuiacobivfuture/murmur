//! What agents ask the Human, with the answers they offer.

use eframe::egui::{Key, Label, RichText, Ui};
use murmur_core::Recipient;
use murmur_proto::{Event, Item, Question, Request, Sender};

use super::{cards, home, waiting};
use crate::{
    action::Action,
    app::App,
    herdr::look,
    icons,
    kit::{self, Button, Field},
    text,
    theme::{self, Palette, Tone},
};

pub fn card(app: &mut App, ui: &mut Ui, session: &str, item: &Item) {
    let Event::Question(question) = &item.event else {
        return;
    };
    let key = (session.to_owned(), Some(item.id));
    let mut written = app.inbox.notes.remove(&key).unwrap_or_default();
    let mut answer = None;
    kit::card(ui, |ui| {
        ui.push_id(item.id, |ui| {
            answer = contents(app, ui, session, item, question, &mut written);
        });
    });
    if !written.is_empty() {
        app.inbox.notes.insert(key, written);
    }
    // The card that was here before may have been meant.
    if let Some(answer) = answer.filter(|_| !app.inbox.is_settling()) {
        send(app, session, item, question, answer);
    }
}

fn contents(
    app: &mut App,
    ui: &mut Ui,
    session: &str,
    item: &Item,
    question: &Question,
    written: &mut String,
) -> Option<String> {
    let from = app.names_in(session).asker(item, &question.from);
    let mut answer = None;
    kit::line(ui, 24.0, |ui| {
        kit::icon(ui, icons::BELL_RINGING, theme::ICON_CARD, Tone::Warn);
        kit::right(ui, |ui| {
            let time = item.timestamp.millis;
            kit::faint(ui, text::when(time, text::now())).on_hover_text(text::exact(time));
            ui.with_layout(
                eframe::egui::Layout::left_to_right(eframe::egui::Align::Center),
                |ui| {
                    let title = format!("{} asks you", app.title_in(session, &from));
                    kit::text(ui, title, theme::bold(theme::BODY), None);
                    kit::faint(ui, from.to_string());
                },
            );
        });
    });
    let color = Palette::of(ui).text;
    let body = RichText::new(text::clean(&question.text)).color(color);
    ui.add(Label::new(look::lined(body)).wrap().selectable(true));
    waiting::reason(ui, "Why", &question.why);
    let is_sent = |action: &Action| matches!(action, Action::Answer(id, _) if *id == item.id);
    let sending = app
        .is_pending_in(session, is_sent)
        .then_some("It is being sent");
    let given = waiting::given(app, session, item).map(|_| "You answered it");
    // Not borrowed from the window, which the lines below change.
    let blocked: Option<&'static str> = app.model.blocked().or(sending).or(given);
    if !question.options.is_empty() {
        ui.horizontal_wrapped(|ui| {
            // Not inside a scope of its own, which would not wrap.
            for option in &question.options {
                let label = text::one_line(option, 200);
                if ui.add(Button::new(&label).blocked(blocked)).clicked() {
                    answer = Some(option.clone());
                }
            }
        });
    }
    let pin = cards::needs_pin(app, session).trim();
    if !pin.is_empty() {
        kit::faint(ui, pin);
    }
    kit::controls(ui, |ui| {
        kit::right(ui, |ui| {
            let empty = written.trim().is_empty();
            let missing = empty.then_some("Write an answer first");
            let button = Button::new("Answer").primary().blocked(blocked.or(missing));
            let mut pressed = ui.add(button).clicked();
            let field =
                Field::new(("answer", session, item.id), "Write another answer").show(ui, written);
            if app.asked.takes_field(&(session.to_owned(), Some(item.id))) {
                field.request_focus();
            }
            pressed |= field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            if pressed && !empty && blocked.is_none() {
                answer = Some(written.trim().to_owned());
            }
        });
    });
    home::its_work_below(app, ui, session, Some(from));
    answer
}

fn send(app: &mut App, session: &str, item: &Item, question: &Question, text: String) {
    let to = app.names_in(session).asker(item, &question.from);
    let request = Request::Send {
        from: Sender::User,
        to: Recipient::Agent(to.clone()),
        text,
        files: Vec::new(),
        reply_to: Some(item.id),
        why: String::new(),
        next: String::new(),
        together: false,
    };
    app.act_in(session, Action::Answer(item.id, to), request);
}
