//! The questions of a dialog, one after the other, each with its choices, a note and an
//! answer of one's own.

mod draft;
mod question;
mod steps;

use eframe::egui::{Context, Ui};
use murmur_proto::{Ask, Choice, Dialog, DialogReply, EntryId, Event, Item};

use self::question::{Asked, own_field, question};
use super::{cards, dialogs};
use crate::{
    app::{App, View},
    icons,
    kit::{self, Area, Button},
    theme,
};

pub use self::draft::Draft;

/// The dialog of an item with its questions.
fn asked(item: &Item) -> Option<(&Dialog, &[Choice])> {
    match &item.event {
        Event::Dialog(dialog) => match &dialog.ask {
            Ask::Questions(questions) if !questions.is_empty() => Some((dialog, questions)),
            _ => None,
        },
        _ => None,
    }
}

/// What was picked and written so far. It has to be put back.
fn take(app: &mut App, room: &str, dialog: EntryId, count: usize) -> Vec<Draft> {
    let cards = cards::of(app, room);
    let mut drafts = cards.drafts.remove(&dialog).unwrap_or_default();
    drafts.resize(count, Draft::default());
    drafts
}

fn put(app: &mut App, room: &str, dialog: EntryId, drafts: Vec<Draft>) {
    if drafts.iter().any(|draft| *draft != Draft::default()) {
        cards::of(app, room).drafts.insert(dialog, drafts);
    }
}

/// Which question is on screen.
fn step_of(app: &mut App, room: &str, dialog: EntryId, count: usize) -> usize {
    let step = cards::of(app, room).steps.get(&dialog).copied();
    step.unwrap_or(0).min(count.saturating_sub(1))
}

/// The places of those without an answer.
fn missing(drafts: &[Draft]) -> Vec<usize> {
    let all = drafts.iter().enumerate();
    let missing = all.filter(|(_, draft)| !draft.is_answer());
    missing.map(|(index, _)| index).collect()
}

fn reply(drafts: &[Draft]) -> DialogReply {
    DialogReply::Picks(drafts.iter().map(Draft::pick).collect())
}

/// Where it goes on from a question that has an answer: to the next one, or to one that
/// was left out. Nothing if all can be sent.
fn next(step: usize, drafts: &[Draft]) -> Option<usize> {
    match step + 1 < drafts.len() {
        true => Some(step + 1),
        false => missing(drafts).first().copied(),
    }
}

/// Returns the answer once it is complete and was sent.
pub fn show(
    app: &mut App,
    ui: &mut Ui,
    room: &str,
    dialog: EntryId,
    questions: &[Choice],
    busy: Option<&str>,
) -> Option<DialogReply> {
    let count = questions.len();
    let step = step_of(app, room, dialog, count);
    let choice = questions.get(step)?;
    let wanted = app.asked.takes_field(&(room.to_owned(), Some(dialog)));
    let has_keys = matches!(app.view, View::Home | View::Shared)
        && !app.herdr.is_open
        && app.prefs.has_letters()
        && !theme::is_small(ui);
    let mut drafts = take(app, room, dialog, count);
    let mut to = None;
    if count > 1 {
        to = steps::steps(ui, questions, &drafts, step);
    }
    let asked = Asked {
        id: (room, dialog, step),
        place: (count > 1).then(|| format!("Question {} of {count}", step + 1)),
        enabled: busy.is_none(),
        wanted,
        has_keys,
    };
    let is_entered = ui
        .push_id(step, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            question(ui, asked, choice, &mut drafts[step])
        })
        .inner;
    let (by, mut is_sent) = foot(app, ui, room, step, &drafts, busy);
    to = to.or(by);
    if is_entered && drafts[step].is_answer() {
        to = next(step, &drafts);
        is_sent = to.is_none();
    }
    let is_ready = busy.is_none() && missing(&drafts).is_empty();
    let reply = (is_sent && is_ready && !cards::of(app, room).has_turned()).then(|| reply(&drafts));
    put(app, room, dialog, drafts);
    if let Some(to) = to {
        cards::of(app, room).turn(dialog, to);
        if is_entered {
            // The keys go on there.
            let card = crate::keys::card_id(&(room.to_owned(), Some(dialog)));
            kit::marks::mark(ui.ctx(), card);
        }
        ui.ctx().request_repaint();
    }
    reply
}

/// The way to the other questions, and to the end. Returns where it leads, and whether
/// the answers are to be sent.
fn foot(
    app: &App,
    ui: &mut Ui,
    room: &str,
    step: usize,
    drafts: &[Draft],
    busy: Option<&str>,
) -> (Option<usize>, bool) {
    let (mut to, mut is_sent) = (None, false);
    let count = drafts.len();
    let missing = missing(drafts);
    let numbers: Vec<_> = missing.iter().map(|one| (one + 1).to_string()).collect();
    let left = match numbers.as_slice() {
        [] => None,
        _ if count == 1 => Some("Choose or write an answer first".to_owned()),
        [one] => Some(format!("Still without an answer: question {one}")),
        all => Some(format!(
            "Still without an answer: questions {}",
            all.join(", ")
        )),
    };
    let is_last = step + 1 == count;
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        kit::controls(ui, |ui| {
            if step > 0 && ui.add(Button::new("Back").blocked(busy)).clicked() {
                to = Some(step - 1);
            }
            if !is_last {
                let next = Button::new("Next question").blocked(busy);
                let next = if left.is_some() { next.primary() } else { next };
                if ui.add(next).clicked() {
                    to = Some(step + 1);
                }
            }
            if is_last || left.is_none() {
                let word = if count == 1 {
                    "Send answer"
                } else {
                    "Send answers"
                };
                let send = Button::new(word).icon(icons::PAPER_PLANE_RIGHT).primary();
                is_sent = ui.add(send.blocked(busy.or(left.as_deref()))).clicked();
            }
        });
        let pin = cards::needs_pin(app, room);
        let about = match &left {
            Some(left) => format!("{left}."),
            None => "Claude goes on with it at once, and the same question in its terminal closes."
                .into(),
        };
        kit::details(ui, format!("{about}{pin}"));
    });
    (to, is_sent)
}

/// A number chooses in the question on screen.
pub fn choose(app: &mut App, ctx: &Context, room: &str, item: &Item, number: usize) {
    let Some((_, questions)) = asked(item) else {
        return;
    };
    if dialogs::busy(app, room, item.id).is_some() {
        return;
    }
    let step = step_of(app, room, item.id, questions.len());
    let Choice {
        options, several, ..
    } = &questions[step];
    let mut drafts = take(app, room, item.id, questions.len());
    let draft = &mut drafts[step];
    if let Some(index) = number.checked_sub(1).filter(|index| *index < options.len()) {
        draft.toggle(u8::try_from(index).unwrap_or(u8::MAX), *several);
    } else if number == options.len() + 1 && !options.is_empty() {
        draft.own = true;
        if !several {
            draft.options.clear();
        }
        Area::focus_in(ctx, own_field((room, item.id, step)));
    }
    put(app, room, item.id, drafts);
}

/// Enter goes on once the question on screen has an answer. Returns whether it has one.
pub fn go_on(app: &mut App, room: &str, item: &Item) -> bool {
    let Some((dialog, questions)) = asked(item) else {
        return false;
    };
    let step = step_of(app, room, item.id, questions.len());
    let drafts = take(app, room, item.id, questions.len());
    let has_answer = drafts[step].is_answer();
    let (to, all) = (next(step, &drafts), reply(&drafts));
    put(app, room, item.id, drafts);
    if !has_answer {
        return false;
    }
    match to {
        Some(to) => cards::of(app, room).turn(item.id, to),
        None => {
            let is_busy = dialogs::busy(app, room, item.id).is_some();
            if !is_busy && !cards::of(app, room).has_turned() {
                dialogs::send(app, room, item, dialog, all);
            }
        }
    }
    true
}
