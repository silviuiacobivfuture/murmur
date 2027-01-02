//! Keys that answer. They only ever act on the card that is marked, and only if
//! that can be seen and nothing has just moved.

use std::time::{Duration, Instant};

use eframe::egui::{Context, Id};
use murmur_proto::{InboxItem, Waiting};

use crate::{
    app::{App, View},
    inbox::{self, Kind, key_of},
    kit::{self, marks},
    theme, threads,
    views::{cards, choices, home, shared, waiting},
};

/// For this long after a card was marked for the Human no key answers.
const SETTLE: Duration = Duration::from_millis(600);
/// How much of a card has to be on screen.
const SEEN: f32 = 40.0;

pub fn card_id(key: &inbox::Key) -> Id {
    Id::unique(("card", key))
}

/// What the marked card is about, and how much of it can be seen.
pub fn marked_entry(app: &App, ctx: &Context) -> Option<(InboxItem, f32)> {
    let mark = marks::marked(ctx)?;
    let mut all = home::all(app).into_iter();
    let entry = all.find(|one| card_id(&key_of(one)) == mark.id)?;
    Some((entry, mark.seen.height()))
}

/// Whether nothing has just moved, and enough of the card can be seen.
fn is_quiet(app: &App, seen: f32) -> bool {
    let rests = |marked: Instant| marked.elapsed() < SETTLE;
    cards::is_steady(app) && !app.asked.marked.is_some_and(rests) && seen >= SEEN
}

/// Answers a message. For a command it goes to the button instead, so that one
/// key never lets anything run.
pub fn marked(app: &mut App, ctx: &Context, allow: bool) -> bool {
    if shared::keys::allow(app, ctx, allow) {
        return true;
    }
    let Some((entry, seen)) = marked_entry(app, ctx) else {
        return mark_first(app, ctx, Kind::Approval) || mark_first(app, ctx, Kind::Permission);
    };
    if !is_quiet(app, seen) {
        return true;
    }
    let key = key_of(&entry);
    match &entry.what {
        Waiting::Approval { item } => {
            if app.model.blocked().is_none()
                && !waiting::is_answering(app, &entry.room, item)
                && let Some(message) = threads::message(item)
            {
                waiting::decide(app, &entry.room, item, message, allow);
            }
        }
        _ if inbox::kind(&entry) == Kind::Permission => app.asked.button = Some((key, allow)),
        _ => {}
    }
    true
}

/// Marks the first card of a kind, without answering anything.
fn mark_first(app: &mut App, ctx: &Context, kind: Kind) -> bool {
    let all = home::all(app);
    let first = all.iter().find(|entry| inbox::kind(entry) == kind);
    let id = first.map(|entry| card_id(&key_of(entry)));
    let Some(id) = id.filter(|id| marks::is_drawn(ctx, *id)) else {
        return false;
    };
    app.asked.rest();
    marks::mark(ctx, id);
    true
}

/// Goes to one of those that wait, and marks it.
pub fn open_card(app: &mut App, card: Option<inbox::Key>) {
    app.go(View::Home);
    app.asked.rest();
    app.home.show(card);
}

/// Goes to the next one. Where one card fills the window, it turns that.
pub fn step(app: &mut App, ctx: &Context, by: isize) -> bool {
    let is_one = app.view == View::Home && !app.herdr.is_open && theme::small(ctx);
    is_one && home::step(app, ctx, by) || marks::step(ctx, by)
}

/// The marked card, if it has questions of Claude, and whether a key may act on it now.
fn marked_questions(app: &App, ctx: &Context) -> Option<(InboxItem, bool)> {
    if app.view != View::Home || app.herdr.is_open {
        return None;
    }
    let (entry, seen) = marked_entry(app, ctx)?;
    let is_quiet = is_quiet(app, seen);
    (inbox::kind(&entry) == Kind::Choice).then_some((entry, is_quiet))
}

/// A number chooses in the marked card. Returns whether there is one.
pub fn choose(app: &mut App, ctx: &Context, number: usize) -> bool {
    if shared::keys::choose(app, ctx, number) {
        return true;
    }
    let Some((entry, is_quiet)) = marked_questions(app, ctx) else {
        return false;
    };
    if is_quiet && let Waiting::Dialog { item } = &entry.what {
        choices::choose(app, ctx, &entry.room, item, number);
    }
    true
}

/// Goes on with the questions of Claude, or goes to what can be written or chosen in the
/// marked card.
pub fn write(app: &mut App, ctx: &Context) -> bool {
    if shared::keys::enter(app, ctx) {
        return true;
    }
    let Some((entry, _)) = marked_entry(app, ctx) else {
        return false;
    };
    let key = key_of(&entry);
    let id = card_id(&key);
    // On a button inside, Enter presses that.
    let is_itself = marks::is_itself(ctx, id);
    if (is_itself || kit::is_on_offer(ctx))
        && let Some((_, is_quiet)) = marked_questions(app, ctx)
        && let Waiting::Dialog { item } = &entry.what
        && (!is_quiet || choices::go_on(app, &entry.room, item))
    {
        // What had the focus is gone with its question.
        marks::mark(ctx, id);
        return true;
    }
    app.asked.field = is_itself.then_some(key);
    is_itself
}
