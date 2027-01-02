//! Keys at the cards of borrowed rooms. A letter only goes to a button, and Enter then
//! presses it. So no single key lets anything happen at somebody else's.

use std::sync::Arc;

use eframe::egui::Context;
use murmur_proto::{Ask, EntryId};

use crate::{
    app::{App, View},
    keys::card_id,
    kit::marks,
    share::{Borrowed, What},
    views::choices,
};

/// Whether there is a card that can be answered.
pub fn may_answer(app: &App) -> bool {
    match app.view {
        View::Home => app.shares.count() > 0,
        View::Shared => {
            let open = app.shares.open.as_ref();
            let one = open.and_then(|open| app.shares.one(&open.key));
            one.is_some_and(|one| one.may_answer() && !one.entries().is_empty())
        }
        _ => false,
    }
}

/// The card that is marked, if it can be answered.
fn marked(app: &App, ctx: &Context) -> Option<(Arc<Borrowed>, EntryId)> {
    if !matches!(app.view, View::Home | View::Shared) || app.herdr.is_open {
        return None;
    }
    let mark = marks::marked(ctx)?;
    app.shares.borrowed().find_map(|one| {
        let entries = one.entries();
        let is_it = |id: EntryId| card_id(&(one.key.clone(), Some(id))) == mark.id;
        let found = entries.iter().find(|entry| is_it(entry.item.id))?;
        one.may_answer_for(&found.who())
            .then(|| (one.clone(), found.item.id))
    })
}

/// Goes to the button that allows, or to the one that denies. Returns whether a card of a
/// borrowed room is marked.
pub fn allow(app: &mut App, ctx: &Context, allow: bool) -> bool {
    let Some((one, id)) = marked(app, ctx) else {
        return false;
    };
    app.asked.button = Some(((one.key.clone(), Some(id)), allow));
    true
}

/// Chooses one of the answers of Claude, and goes to one of those of another question.
pub fn choose(app: &mut App, ctx: &Context, number: usize) -> bool {
    let Some((one, id)) = marked(app, ctx) else {
        return false;
    };
    let entries = one.entries();
    let Some(entry) = entries.iter().find(|entry| entry.item.id == id) else {
        return true;
    };
    match entry.what {
        What::Dialog(dialog) if matches!(dialog.ask, Ask::Questions(_)) => {
            if app.shares.is_steady() && app.guest_busy(&one.key, id).is_none() {
                choices::choose(app, ctx, &one.key, entry.item, number);
            }
        }
        What::Question(question) if (1..=question.options.len()).contains(&number) => {
            app.asked.option = Some(((one.key.clone(), Some(id)), number - 1));
        }
        _ => {}
    }
    true
}

/// Goes into the marked card: to what can be written, or to the button that allows.
pub fn enter(app: &mut App, ctx: &Context) -> bool {
    let Some((one, id)) = marked(app, ctx) else {
        return false;
    };
    let key = (one.key.clone(), Some(id));
    let is_itself = marks::is_itself(ctx, card_id(&key));
    let entries = one.entries();
    let entry = entries.iter().find(|entry| entry.item.id == id);
    let Some(entry) = entry else {
        return false;
    };
    let is_choice =
        matches!(entry.what, What::Dialog(dialog) if matches!(dialog.ask, Ask::Questions(_)));
    if is_choice && (is_itself || crate::kit::is_on_offer(ctx)) {
        let is_ready = app.shares.is_steady() && app.guest_busy(&one.key, id).is_none();
        if !is_ready || choices::go_on(app, &one.key, entry.item) {
            marks::mark(ctx, card_id(&key));
            return true;
        }
    }
    // On a button inside, Enter presses that.
    if !is_itself {
        return false;
    }
    match entry.what {
        What::Question(_) => app.asked.field = Some(key),
        What::Dialog(_) if is_choice => app.asked.field = Some(key),
        _ => app.asked.button = Some((key, true)),
    }
    true
}
