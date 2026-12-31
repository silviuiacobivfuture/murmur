//! What single keys do.

use eframe::egui::{
    Context, Id,
    text::{CCursor, CCursorRange},
    text_edit::TextEditState,
};
use murmur_core::Recipient;

use super::answer;
use crate::{
    app::{App, View},
    kit::marks,
    overlays::{Overlay, files::FilePicker, finder::Finder},
    place::Spot,
    text,
    views::{conversations, home, message},
};

pub fn select_all(ctx: &Context, id: Id, length: usize) {
    if let Some(mut state) = TextEditState::load(ctx, id) {
        let all = CCursorRange::two(CCursor::new(0), CCursor::new(length));
        state.cursor.set_char_range(Some(all));
        state.store(ctx, id);
    }
}

/// Escape has nothing to leave but the window.
pub fn is_free(app: &App) -> bool {
    !has_way_back(app)
}

/// One conversation, agent or room fills the view.
pub fn has_way_back(app: &App) -> bool {
    app.is_alone() || app.managing.is_open()
}

pub fn search(app: &mut App, _: &Context) -> bool {
    match app.asked.has_search {
        true => app.asked.search = true,
        // On a small window there is no field above one conversation.
        false => app.overlay = Some(Overlay::Finder(Finder::go_to())),
    }
    true
}

pub fn turn_view(app: &mut App, by: isize) -> bool {
    // The work of an agent belongs to the agents.
    let now = match app.view {
        View::Work => View::Agents,
        View::Task => View::Tasks,
        View::Plane => View::Settings,
        View::Guide => View::Home,
        view => view,
    };
    let count = View::ALL.len();
    let now = View::ALL.iter().position(|view| *view == now).unwrap_or(0);
    app.go(View::ALL[(now + count).saturating_add_signed(by) % count]);
    true
}

pub fn next_talk(app: &mut App, by: isize) -> bool {
    let all = conversations::listed(app);
    let now = all
        .iter()
        .position(|with| Some(with) == app.talk.selected.as_ref());
    let next = match now {
        Some(now) => now.checked_add_signed(by),
        None => Some(0),
    };
    if let Some(with) = next.and_then(|next| all.get(next)) {
        app.open(with.clone());
        app.talk.reveal = true;
    }
    true
}

pub fn attach(app: &mut App, ctx: &Context) -> bool {
    let with = app.talk.selected.clone();
    app.overlay = with.map(|with| Overlay::Files(FilePicker::attach(with, ctx)));
    true
}

pub fn reply(app: &mut App, ctx: &Context) -> bool {
    let Some(with) = app.talk.selected.clone() else {
        return false;
    };
    let thread = app.model.sorted.thread(&with);
    let entries = thread.map_or(&[][..], |thread| &thread.entries);
    let marked = marks::marked(ctx).map(|mark| mark.id);
    let is_marked = |entry: &&crate::threads::Entry| Some(message::mark(entry.id())) == marked;
    let entry = entries.iter().rev().find(is_marked).or(entries.last());
    let Some((entry, said)) = entry.and_then(|entry| Some((entry, entry.message()?))) else {
        return false;
    };
    let answered = (entry.id(), text::one_line(&said.text, 80));
    app.talk.drafts.entry(with).or_default().reply = Some(answered);
    app.talk.focus = true;
    true
}

pub fn has_other_side(app: &App) -> bool {
    match app.view {
        View::Home => !app.inbox.open().is_empty(),
        _ => matches!(app.opened_with(), Some(Recipient::Agent(_))),
    }
}

/// Goes from the messages with an agent to its work and back, and from a card
/// to the work of the agent that waits.
pub fn other_side(app: &mut App, ctx: &Context) -> bool {
    if app.view == View::Home {
        let entry = answer::marked_entry(app, ctx);
        let who = entry.and_then(|(entry, _)| Some((home::who_waits(app, &entry)?, entry)));
        let Some((who, entry)) = who else {
            return false;
        };
        let spot = Spot {
            room: entry.room,
            view: View::Work,
            who: Some(Recipient::Agent(who)),
        };
        app.go_to(ctx, spot);
        return true;
    }
    let Some(Recipient::Agent(who)) = app.opened_with() else {
        return false;
    };
    if app.view == View::Work {
        app.open(Recipient::Agent(who));
    } else if app.model.agent(&who).is_some() {
        app.open_agent(who);
    }
    true
}
