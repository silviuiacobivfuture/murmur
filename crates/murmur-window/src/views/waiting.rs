//! The question whether a message may be delivered. It is on every page, since
//! agents stand still until it is answered.

use eframe::egui::{Align, Color32, CornerRadius, Frame, Layout, Margin, Stroke, Ui};
use murmur_proto::{Ask, Dialog, Event, Item, Message, Request, Status};

use super::{cards, dialogs, roles, takeovers};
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

/// What waits, above every view but the one that lists it. Takeovers are apart
/// from it and end soon, so they are on every view.
pub fn bar(app: &mut App, ui: &mut Ui) {
    let Some(status) = app.model.status.clone() else {
        return;
    };
    roles::stand_in(ui, &status);
    takeovers::bar(app, ui, &status);
    if app.view == View::Approvals {
        return;
    }
    // First, because it is denied if nobody answers for 10 minutes.
    let is_permission = |dialog: &Dialog| matches!(dialog.ask, Ask::Permission(_));
    let mut dialogs = open_dialogs(&status);
    if let Some((item, dialog)) = dialogs.find(|(_, dialog)| is_permission(dialog)) {
        return dialog_bar(app, ui, &status, item, dialog);
    }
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
    warning(ui, |ui| {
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
    if let Some(allow) = answer {
        decide(app, item, message, allow);
    }
}

/// A box above a view, in the colour of what it is about.
pub fn notice(ui: &mut Ui, fill: Color32, edge: Stroke, contents: impl FnOnce(&mut Ui)) {
    Frame::new()
        .fill(fill)
        .stroke(edge)
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 4.0;
            contents(ui);
        });
    ui.add_space(theme::GAP);
}

fn warning(ui: &mut Ui, contents: impl FnOnce(&mut Ui)) {
    let fill = Palette::of(ui).wash(Tone::Warn);
    notice(ui, fill, Stroke::NONE, contents);
}

/// Wraps, because it holds the names that the answer depends on.
fn title(ui: &mut Ui, text: String) {
    ui.horizontal_top(|ui| {
        kit::icon(ui, icons::BELL_RINGING, theme::ICON_LIST, Tone::Warn);
        cards::strong(ui, &text);
    });
}

/// Something that is answered in the list, with the way there.
fn ask_bar(app: &mut App, ui: &mut Ui, (name, about, label): (String, &str, &str), more: usize) {
    warning(ui, |ui| {
        title(ui, name);
        // About three lines of a small window.
        let limit = if theme::is_small(ui) { 110 } else { 300 };
        kit::note(ui, text::one_line(about, limit));
        let label = match more {
            0 => label.to_owned(),
            _ => format!("{label}, {more} more"),
        };
        if ui.add(Button::new(&label).primary()).clicked() {
            app.view = View::Approvals;
        }
    });
}

fn open_dialogs(status: &Status) -> impl Iterator<Item = (&Item, &Dialog)> {
    status.dialogs.iter().filter_map(|item| match &item.event {
        Event::Dialog(dialog) => Some((item, dialog)),
        _ => None,
    })
}

/// All that waits in the list, besides the one that is shown.
fn others(status: &Status) -> usize {
    let messages = status.approvals.len() + status.questions.len();
    (messages + cards::waiting(status)).saturating_sub(1)
}

fn dialog_bar(app: &mut App, ui: &mut Ui, status: &Status, item: &Item, dialog: &Dialog) {
    let (about, label) = match &dialog.ask {
        Ask::Permission(permission) => (permission.detail.as_str(), "Look at it"),
        Ask::Questions(questions) => {
            let first = questions.first();
            (first.map_or("", |choice| choice.text.as_str()), "Answer")
        }
    };
    let name = dialogs::title(app, item, dialog);
    ask_bar(app, ui, (name, about, label), others(status));
}

/// The oldest question of an agent, once no message waits, and then the rest.
fn asked(app: &mut App, ui: &mut Ui, status: &Status) {
    let mut questions = status
        .questions
        .iter()
        .filter_map(|item| match &item.event {
            Event::Question(question) => Some((item, question)),
            _ => None,
        });
    if let Some((item, question)) = questions.next() {
        let name = format!("{}@{} asks you", question.from, item.machine);
        let more = questions.count();
        return ask_bar(app, ui, (name, &question.text, "Answer"), more);
    }
    if let Some((item, dialog)) = open_dialogs(status).next() {
        return dialog_bar(app, ui, status, item, dialog);
    }
    if cards::is_leaderless(status) {
        let about = "Nobody leads your agents. You decide whether to wait, choose another or \
                     start a new one.";
        let name = "The orchestrator is away".into();
        ask_bar(app, ui, (name, about, "Choose"), others(status));
    }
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
