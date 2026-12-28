//! Keys that answer. They only ever act on the card that is marked, and only if
//! that can be seen and nothing has just moved.

use std::time::{Duration, Instant};

use eframe::egui::{Context, Id};
use murmur_proto::{InboxItem, Waiting};

use crate::{
    app::{App, View},
    inbox::{self, Kind, key_of},
    kit::marks,
    threads,
    views::{cards, waiting},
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
    let open = app.inbox.open();
    let entry = open.iter().find(|one| card_id(&key_of(one)) == mark.id)?;
    Some((entry.clone(), mark.seen.height()))
}

/// Answers a message. For a command it goes to the button instead, so that one
/// key never lets anything run.
pub fn marked(app: &mut App, ctx: &Context, allow: bool) -> bool {
    let Some((entry, seen)) = marked_entry(app, ctx) else {
        return mark_first(app, ctx, Kind::Approval) || mark_first(app, ctx, Kind::Permission);
    };
    let rests = |marked: Instant| marked.elapsed() < SETTLE;
    if !cards::is_steady(app) || app.asked.marked.is_some_and(rests) || seen < SEEN {
        return true;
    }
    let key = key_of(&entry);
    match &entry.what {
        Waiting::Approval { item } => {
            if app.model.blocked().is_none()
                && !waiting::is_answering(app, &entry.session, item)
                && let Some(message) = threads::message(item)
            {
                waiting::decide(app, &entry.session, item, message, allow);
            }
        }
        _ if inbox::kind(&entry) == Kind::Permission => app.asked.button = Some((key, allow)),
        _ => {}
    }
    true
}

/// Marks the first card of a kind, without answering anything.
fn mark_first(app: &mut App, ctx: &Context, kind: Kind) -> bool {
    let open = app.inbox.open();
    let first = open.iter().find(|entry| inbox::kind(entry) == kind);
    let id = first.map(|entry| card_id(&key_of(entry)));
    let Some(id) = id.filter(|id| marks::is_drawn(ctx, *id)) else {
        return false;
    };
    app.asked.marked = Some(Instant::now());
    marks::mark(ctx, id);
    true
}

/// Goes to the first of what waits.
pub fn open(app: &mut App, ctx: &Context) -> bool {
    app.go(View::Home);
    app.asked.marked = Some(Instant::now());
    if let Some(first) = app.inbox.open().first() {
        marks::mark(ctx, card_id(&key_of(first)));
    }
    true
}

/// Goes to what can be written or chosen in the marked card.
pub fn write(app: &mut App, ctx: &Context) -> bool {
    let key = marked_entry(app, ctx).map(|(entry, _)| key_of(&entry));
    // On a button inside, Enter presses that.
    app.asked.field = key.filter(|key| marks::is_itself(ctx, card_id(key)));
    app.asked.field.is_some()
}
