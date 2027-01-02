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
    threads::Entry,
    views::{
        conversations, home, message,
        ways::{self, Way},
    },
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
    let finds = app.view == View::Messages && app.talk.find.is_some();
    finds || app.is_alone() || app.managing.is_open()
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
    let all = View::TABS;
    let now = app.view.tab();
    let now = all.iter().position(|view| *view == now).unwrap_or(0);
    app.go(all[(now + all.len()).saturating_add_signed(by) % all.len()]);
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
    let with = with.filter(|with| !app.tell_closed(with));
    app.overlay = with.map(|with| Overlay::Files(FilePicker::attach(with, ctx)));
    true
}

/// The message that is marked, or else the last one that fits.
fn marked_message(app: &App, ctx: &Context, way: Option<Way>) -> Option<Entry> {
    let with = app.talk.selected.as_ref()?;
    let entries = &app.model.sorted.thread(with)?.entries;
    let fits = |entry: &&Entry| way.is_none_or(|way| ways::fits(app, entry, way));
    let marked = marks::marked(ctx).map(|mark| mark.id);
    let is_marked = |entry: &&Entry| Some(message::mark(entry.id())) == marked;
    let found = match entries.iter().rev().find(is_marked) {
        Some(entry) => Some(entry).filter(fits),
        None => entries.iter().rev().find(fits),
    };
    found.cloned()
}

/// Does something with a message.
pub fn on_message(app: &mut App, ctx: &Context, way: Way) -> bool {
    // It writes something, and there is no place for that.
    if matches!(way, Way::Reply | Way::Edit)
        && let Some(with) = app.talk.selected.clone()
        && app.tell_closed(&with)
    {
        return true;
    }
    let entry = marked_message(app, ctx, Some(way));
    let (Some(entry), Some(with)) = (entry, app.talk.selected.clone()) else {
        return false;
    };
    if way == Way::Edit && app.model.blocked().is_some() {
        return false;
    }
    app.go_way(&with, &entry, way);
    true
}

/// Opens the menu of a message.
pub fn more(app: &mut App, ctx: &Context) -> bool {
    let Some(id) = marked_message(app, ctx, None).map(|entry| entry.id()) else {
        return false;
    };
    app.talk.more = Some(id);
    // Only one that is drawn can open its menu.
    if ctx.read_response(message::mark(id)).is_none() {
        app.talk.seek = Some(id);
    }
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
