//! What agents ask the Human, with the answers they offer.

use eframe::egui::{Key, Label, RichText, Ui};
use murmur_core::{Address, Recipient};
use murmur_proto::{Event, Item, Question, Request, Sender};

use crate::{
    action::Action,
    app::App,
    icons,
    kit::{self, Button, Field},
    text,
    theme::{self, Palette, Tone},
};

pub fn cards(app: &mut App, ui: &mut Ui, open: &[Item]) {
    for item in open {
        let Event::Question(question) = &item.event else {
            continue;
        };
        let mut written = app.talk.notes.remove(&item.id).unwrap_or_default();
        let mut answer = None;
        kit::card(ui, |ui| {
            ui.push_id(item.id, |ui| {
                answer = card(app, ui, item, question, &mut written);
            });
        });
        ui.add_space(4.0);
        if let Some(answer) = answer {
            send(app, item, question, answer);
        }
        if !written.is_empty() {
            app.talk.notes.insert(item.id, written);
        }
    }
}

fn from(item: &Item, question: &Question) -> Address {
    Address {
        agent: question.from.clone(),
        machine: item.machine.clone(),
    }
}

fn card(
    app: &App,
    ui: &mut Ui,
    item: &Item,
    question: &Question,
    written: &mut String,
) -> Option<String> {
    let from = from(item, question);
    let mut answer = None;
    kit::line(ui, 24.0, |ui| {
        kit::icon(ui, icons::BELL_RINGING, 16.0, Tone::Accent);
        kit::right(ui, |ui| {
            let time = item.timestamp.millis;
            kit::faint(ui, text::when(time, text::now())).on_hover_text(text::exact(time));
            ui.with_layout(
                eframe::egui::Layout::left_to_right(eframe::egui::Align::Center),
                |ui| {
                    let title = format!("{} asks you", app.model.title(&from));
                    kit::text(ui, title, theme::bold(theme::BODY), None);
                    kit::faint(ui, from.to_string());
                },
            );
        });
    });
    let color = Palette::of(ui).text;
    let body = RichText::new(text::clean(&question.text)).color(color);
    ui.add(Label::new(body).wrap().selectable(true));
    super::waiting::reason(ui, "Why", &question.why);
    let is_sent = |action: &Action| matches!(action, Action::Answer(id, _) if *id == item.id);
    let sending = app.is_pending(is_sent).then_some("It is being sent");
    let blocked = app.model.blocked().or(sending);
    if !question.options.is_empty() {
        ui.horizontal_wrapped(|ui| {
            for (n, option) in question.options.iter().enumerate() {
                let label = text::one_line(option, 200);
                ui.push_id(n, |ui| {
                    if ui.add(Button::new(&label).blocked(blocked)).clicked() {
                        answer = Some(option.clone());
                    }
                });
            }
        });
    }
    kit::line(ui, theme::CONTROL, |ui| {
        kit::right(ui, |ui| {
            let empty = written.trim().is_empty();
            let missing = empty.then_some("Write an answer first");
            let button = Button::new("Answer").primary().blocked(blocked.or(missing));
            let mut pressed = ui.add(button).clicked();
            let field = Field::new(("answer", item.id), "Write another answer").show(ui, written);
            pressed |= field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            if pressed && !empty && blocked.is_none() {
                answer = Some(written.trim().to_owned());
            }
        });
    });
    answer
}

fn send(app: &mut App, item: &Item, question: &Question, text: String) {
    let to = from(item, question);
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
    app.act(Action::Answer(item.id, to), request);
}
