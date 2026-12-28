//! The question whether a message may be delivered. It is on every page, since
//! agents stand still until it is answered.

use eframe::egui::{Align, CornerRadius, Frame, Label, Layout, Margin, RichText, Ui};
use murmur_proto::{Event, Item, Message, Request, Status};

use crate::{
    action::Action,
    app::{App, View},
    icons,
    kit::{self, Button},
    outbox::Change,
    people, text,
    theme::{self, Palette, Tone},
    threads,
};

pub fn decide(app: &mut App, item: &Item, message: &Message, allow: bool) {
    let from = writer(app, item, message);
    let note = app.talk.notes.get(&item.id).cloned().unwrap_or_default();
    app.act(
        Action::Change(Change::Decide {
            message: item.id,
            machine: message.machine,
            allow,
            from,
        }),
        Request::Decide {
            message: item.id,
            allow,
            note,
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

pub fn is_answering(app: &App, item: &Item) -> bool {
    let pending = |action: &Action| matches!(action, Action::Change(Change::Decide { message, .. }) if *message == item.id);
    app.model.outbox.answer(item.id).is_some() || app.is_pending(pending)
}

pub fn writer(app: &App, item: &Item, message: &Message) -> String {
    let human = people::author(item);
    match app.model.names.author(item, message) {
        Some(address) => {
            let title = app.model.title(&address);
            format!("{title}{}", people::of(human.as_deref()))
        }
        None => human.unwrap_or_else(|| format!("the Human on {}", item.machine)),
    }
}

/// The oldest open question, above every page but the one that lists them all.
pub fn bar(app: &mut App, ui: &mut Ui) {
    if app.view == View::Approvals {
        return;
    }
    let Some(status) = app.model.status.clone() else {
        return;
    };
    let mut open = status.approvals.iter().filter(|i| !is_answering(app, i));
    let Some((item, message)) = open.find_map(|item| Some((item, threads::message(item)?))) else {
        return asked(app, ui, &status);
    };
    let more = open.count();
    let to = app.model.names.receiver(message);
    let question = format!(
        "Allow {} on {} to message {} on {}?",
        writer(app, item, message),
        item.machine,
        app.model.title(&to),
        to.machine
    );
    let mut answer = None;
    Frame::new()
        .fill(Palette::of(ui).wash(Tone::Warn))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 4.0;
            title(ui, question);
            let said = match text::one_line(&message.text, 300) {
                said if said.trim().is_empty() => "(no text)".into(),
                said => said,
            };
            kit::note(ui, said);
            context(ui, item);
            kit::controls(ui, |ui| {
                kit::right(ui, |ui| {
                    let all = match more {
                        0 => "Details".into(),
                        _ => format!("{more} more"),
                    };
                    if ui.add(Button::new(&all).bare()).clicked() {
                        app.view = View::Approvals;
                    }
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        answer = buttons(app, ui);
                        // The question says it already.
                        if !theme::is_small(ui) {
                            kit::faint(ui, "Not delivered until you answer");
                        }
                    });
                });
            });
        });
    ui.add_space(theme::GAP);
    if let Some(allow) = answer {
        decide(app, item, message, allow);
    }
}

/// Wraps, because it holds the names that the answer depends on.
fn title(ui: &mut Ui, text: String) {
    ui.horizontal_top(|ui| {
        kit::icon(ui, icons::BELL_RINGING, theme::ICON_LIST, Tone::Warn);
        let text = RichText::new(text).font(theme::bold(theme::BODY));
        ui.add(Label::new(text).wrap());
    });
}

/// The oldest question of an agent, once no message waits.
fn asked(app: &mut App, ui: &mut Ui, status: &Status) {
    let mut questions = status
        .questions
        .iter()
        .filter_map(|item| match &item.event {
            Event::Question(question) => Some((item, question)),
            _ => None,
        });
    let Some((item, question)) = questions.next() else {
        return;
    };
    let more = questions.count();
    Frame::new()
        .fill(Palette::of(ui).wash(Tone::Warn))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            title(ui, format!("{}@{} asks you", question.from, item.machine));
            kit::note(ui, text::one_line(&question.text, 300));
            let label = match more {
                0 => "Answer".to_owned(),
                _ => format!("Answer, {more} more"),
            };
            if ui.add(Button::new(&label).primary()).clicked() {
                app.view = View::Approvals;
            }
        });
    ui.add_space(theme::GAP);
}

/// Returns the answer if one of the buttons was pressed.
pub fn buttons(app: &App, ui: &mut Ui) -> Option<bool> {
    let blocked = app.model.blocked();
    let allow = Button::new("Allow").icon(icons::CHECK).primary();
    let allow = ui.add(allow.blocked(blocked)).clicked();
    let deny = Button::new("Deny").icon(icons::X).danger();
    let deny = ui.add(deny.blocked(blocked)).clicked();
    (allow || deny).then_some(allow)
}
