//! The question whether a message may be delivered. It is on every page, since
//! agents stand still until it is answered.

use eframe::egui::{Align, Color32, Label, Layout, Ui, UiBuilder, text::LayoutJob};
use murmur_proto::{Ask, Dialog, Event, Item, Message, Request, Status};

use super::{cards, changes, dialogs, roles, takeovers, updates, waiting_line};
use crate::{
    action::Action,
    app::{App, View},
    icons, keys,
    kit::{self, Button},
    outbox::Change,
    people, text,
    theme::{self, Palette},
    threads,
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

/// What waits, above every view but the one that lists it. Takeovers are apart
/// from it and end soon, so they are on every view.
pub fn bar(app: &mut App, ui: &mut Ui) {
    let Some(status) = app.model.status.clone() else {
        return;
    };
    roles::stand_in(ui, &status);
    takeovers::bar(app, ui);
    if app.view == View::Home {
        return;
    }
    if theme::is_narrow(ui.ctx()) {
        return waiting_line::show(app, ui);
    }
    if updates::bar(app, ui) {
        return;
    }
    // First, because it is denied if nobody answers for 10 minutes.
    let is_permission = |dialog: &Dialog| matches!(dialog.ask, Ask::Permission(_));
    let mut dialogs = open_dialogs(&status);
    if let Some((item, dialog)) = dialogs.find(|(_, dialog)| is_permission(dialog)) {
        return dialog_bar(app, ui, item, dialog);
    }
    let here = app.here();
    let approvals = status.approvals.iter();
    let mut open = approvals.filter(|i| !is_answering(app, &here, i));
    let Some((item, message)) = open.find_map(|item| Some((item, threads::message(item)?))) else {
        return asked(app, ui, &status);
    };
    let more = open.count();
    let to = app.model.names.receiver(message);
    let question = format!(
        "Allow {} to message {}?",
        writer(app, &here, item, message),
        app.model.words(&to)
    );
    let said = match text::one_line(&message.text, 300) {
        said if said.trim().is_empty() => "(no text)".into(),
        said => said,
    };
    let all = match more {
        0 => "Details".into(),
        _ => format!("{more} more"),
    };
    let warn = Palette::of(ui).warn;
    let about = |ui: &mut Ui| {
        said_shortly(ui, said);
        context(ui, item);
        kit::faint(ui, "Not delivered until you answer");
    };
    let mut wants_all = false;
    let answer = asking(ui, (icons::BELL_RINGING, warn), &question, about, |ui| {
        // The last one is drawn first, from the right.
        let answer = answers(ui, app.model.blocked());
        let details = Button::new(&all).bare().tip("O");
        wants_all = ui.add(details).clicked();
        answer
    });
    if wants_all {
        keys::open_waiting(app, ui.ctx());
    }
    if let Some(allow) = answer {
        decide(app, &here, item, message, allow);
    }
}

/// What is asked, and beside it what can be done. The title wraps, because it
/// holds the names that the answer depends on.
pub fn asking<R>(
    ui: &mut Ui,
    (glyph, color): (&str, Color32),
    title: &str,
    about: impl FnOnce(&mut Ui),
    actions: impl FnOnce(&mut Ui) -> R,
) -> R {
    let id = ui.scope_id().with(("actions", glyph));
    let known: Option<f32> = ui.data(|data| data.get_temp(id));
    let (result, width) = kit::notice(ui, color, |ui| {
        let whole = ui.available_rect_before_wrap();
        let space = known.unwrap_or(240.0);
        let mut place = whole;
        place.max.x -= space + 16.0;
        let across = Layout::left_to_right(Align::Min);
        let text = ui.scope_builder(UiBuilder::new().max_rect(place).layout(across), |ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            kit::icon_in(ui, glyph, theme::ICON_LIST, color);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                cards::strong(ui, title);
                about(ui);
            });
        });
        let mut place = whole;
        place.set_height(text.response.rect.height().max(theme::CONTROL));
        let across = Layout::right_to_left(Align::Center);
        let beside = UiBuilder::new().max_rect(place).layout(across);
        let actions = ui.scope_builder(beside, actions);
        (actions.inner, actions.response.rect.width())
    });
    if known.is_none_or(|known| (known - width).abs() > 0.5) {
        ui.data_mut(|data| data.insert_temp(id, width));
        ui.ctx()
            .request_discard("the room for the buttons is known now");
    }
    result
}

/// On two lines at most.
pub fn said_shortly(ui: &mut Ui, said: String) {
    let (color, width) = (Palette::of(ui).soft, ui.available_width());
    let mut job = LayoutJob::simple(said, theme::regular(theme::BODY), color, width);
    job.wrap.max_rows = 2;
    for section in &mut job.sections {
        section.format.line_height = Some(theme::LINE);
    }
    ui.add(Label::new(job).wrap());
}

/// Something that is answered in the list, with the way there.
fn ask_bar(app: &mut App, ui: &mut Ui, (name, about, label): (String, &str, &str), more: usize) {
    let label = match more {
        0 => label.to_owned(),
        _ => format!("{label}, {more} more"),
    };
    let warn = Palette::of(ui).warn;
    let about = |ui: &mut Ui| said_shortly(ui, text::one_line(about, 300));
    let clicked = asking(ui, (icons::BELL_RINGING, warn), &name, about, |ui| {
        ui.add(Button::new(&label).primary().tip("O")).clicked()
    });
    if clicked {
        keys::open_waiting(app, ui.ctx());
    }
}

fn open_dialogs(status: &Status) -> impl Iterator<Item = (&Item, &Dialog)> {
    status.dialogs.iter().filter_map(|item| match &item.event {
        Event::Dialog(dialog) => Some((item, dialog)),
        _ => None,
    })
}

/// All that waits, in any room, besides the one that is shown.
fn others(app: &App) -> usize {
    app.inbox.open().len().saturating_sub(1)
}

fn dialog_bar(app: &mut App, ui: &mut Ui, item: &Item, dialog: &Dialog) {
    let (about, label) = match &dialog.ask {
        Ask::Permission(permission) => (permission.detail.as_str(), "Look at it"),
        Ask::Questions(questions) => {
            let first = questions.first();
            (first.map_or("", |choice| choice.text.as_str()), "Answer")
        }
    };
    let name = dialogs::title(app, &app.here(), item, dialog);
    ask_bar(app, ui, (name, about, label), others(app));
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
        return dialog_bar(app, ui, item, dialog);
    }
    if let Some(change) = status.changes.first() {
        let name = changes::wisher_in(app, &app.here(), change);
        return ask_bar(app, ui, (name, &change.why, "Look at it"), others(app));
    }
    if cards::is_leaderless(status) {
        let about = "Nobody leads your agents. You decide whether to wait, choose another or \
                     start a new one.";
        let name = "The lead is away".into();
        ask_bar(app, ui, (name, about, "Choose"), others(app));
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

/// The same from the right to the left.
fn answers(ui: &mut Ui, blocked: Option<&str>) -> Option<bool> {
    let deny = Button::new("Deny").icon(icons::X).danger();
    let deny = ui.add(deny.blocked(blocked)).clicked();
    let allow = Button::new("Allow").icon(icons::CHECK).primary();
    let allow = ui.add(allow.blocked(blocked)).clicked();
    (allow || deny).then_some(allow)
}
