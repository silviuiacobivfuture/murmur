//! The list of all keys, for what they do and for the help.

use super::{
    Binding,
    Group::{self, Everywhere, Here, Writing},
    Run, acts, answer, marks,
};
use crate::{
    app::{App, View},
    inbox::{self, Kind},
    overlays::{Overlay, finder::Finder},
};

const fn key(
    group: Group,
    presses: &'static str,
    about: &'static str,
    works: fn(&App) -> bool,
    run: Run,
) -> Binding {
    Binding {
        group,
        presses,
        about,
        works,
        run: Some(run),
    }
}

/// Is only told of.
const fn told(
    group: Group,
    presses: &'static str,
    about: &'static str,
    works: fn(&App) -> bool,
) -> Binding {
    Binding {
        group,
        presses,
        about,
        works,
        run: None,
    }
}

fn always(_: &App) -> bool {
    true
}

fn blocks(app: &App, kinds: &[Kind]) -> bool {
    let open = app.inbox.open();
    app.view == View::Home && open.iter().any(|entry| kinds.contains(&inbox::kind(entry)))
}

fn asks_message(app: &App) -> bool {
    blocks(app, &[Kind::Approval])
}

fn asks_permission(app: &App) -> bool {
    blocks(app, &[Kind::Permission])
}

fn asks_words(app: &App) -> bool {
    let kinds = [
        Kind::Approval,
        Kind::Question,
        Kind::Permission,
        Kind::Choice,
    ];
    blocks(app, &kinds)
}

fn is_talking(app: &App) -> bool {
    app.view == View::Messages && app.talk.selected.is_some()
}

fn searches(app: &App) -> bool {
    matches!(app.view, View::Messages | View::Clipboard)
}

fn open_finder(app: &mut App, finder: Finder) -> bool {
    app.overlay = Some(Overlay::Finder(finder));
    true
}

fn open_help(app: &mut App) -> bool {
    app.overlay = Some(Overlay::Help);
    true
}

pub const KEYS: &[Binding] = &[
    key(Here, "j down", "Next in the list", always, |_, ctx| {
        marks::step(ctx, 1)
    }),
    key(Here, "k up", "The one before", always, |_, ctx| {
        marks::step(ctx, -1)
    }),
    told(Here, "enter", "Open what is marked", |app| {
        app.view != View::Home || app.inbox.open().is_empty()
    }),
    key(
        Here,
        "a",
        "Allow the marked message",
        asks_message,
        |app, ctx| answer::marked(app, ctx, true),
    ),
    key(Here, "d", "Deny it", asks_message, |app, ctx| {
        answer::marked(app, ctx, false)
    }),
    key(
        Here,
        "a",
        "At a command: go to Allow. Enter then presses it",
        asks_permission,
        |app, ctx| answer::marked(app, ctx, true),
    ),
    key(
        Here,
        "d",
        "At a command: go to Deny",
        asks_permission,
        |app, ctx| answer::marked(app, ctx, false),
    ),
    key(
        Here,
        "enter",
        "Answer the marked card, or add a note",
        asks_words,
        answer::write,
    ),
    key(
        Here,
        "w",
        "Write",
        |app| app.opened_with().is_some(),
        |app, _| {
            app.talk.focus = true;
            true
        },
    ),
    key(
        Here,
        "r",
        "Reply to the marked message, or the last one",
        is_talking,
        acts::reply,
    ),
    key(
        Here,
        "v",
        "Its work, or its messages",
        acts::has_other_side,
        acts::other_side,
    ),
    key(Here, "/ ctrl+f", "Search here", searches, acts::search),
    key(
        Here,
        "/",
        "Find a view, agent or group",
        |app| !searches(app),
        |app, _| open_finder(app, Finder::go_to()),
    ),
    key(
        Here,
        "alt+down",
        "Next conversation",
        |app| app.view == View::Messages,
        |app, _| acts::next_talk(app, 1),
    ),
    key(
        Here,
        "alt+up",
        "The one before",
        |app| app.view == View::Messages,
        |app, _| acts::next_talk(app, -1),
    ),
    key(Here, "ctrl+o", "Attach files", is_talking, acts::attach),
    // It comes as an event of its own, which the view takes.
    told(Here, "ctrl+c", "Copy the chosen item", |app| {
        app.view == View::Clipboard
    }),
    key(Here, "escape", "Back", acts::has_way_back, |app, _| {
        app.go_back();
        true
    }),
    key(
        Everywhere,
        "o",
        "Go to what waits for you",
        |app| !app.inbox.open().is_empty(),
        answer::open,
    ),
    told(Everywhere, "1–5 ctrl+1–5", "Open a view", always),
    key(Everywhere, "alt+pagedown", "Next view", always, |app, _| {
        acts::turn_view(app, 1)
    }),
    key(
        Everywhere,
        "alt+pageup",
        "The one before",
        always,
        |app, _| acts::turn_view(app, -1),
    ),
    key(
        Everywhere,
        "ctrl+tab ctrl+pagedown",
        "",
        always,
        |app, _| acts::turn_view(app, 1),
    ),
    key(
        Everywhere,
        "ctrl+shift+tab ctrl+pageup",
        "",
        always,
        |app, _| acts::turn_view(app, -1),
    ),
    key(
        Everywhere,
        "ctrl+k",
        "Go to a view, agent or group",
        always,
        |app, _| open_finder(app, Finder::go_to()),
    ),
    key(Everywhere, "n alt+n", "New message", always, |app, _| {
        open_finder(app, Finder::write())
    }),
    key(Everywhere, "ctrl+n", "", always, |app, _| {
        open_finder(app, Finder::write())
    }),
    key(Everywhere, "s", "Choose a room", always, |app, _| {
        match app.rooms().len() > 1 {
            true => app.asked.rooms = true,
            false => app.go(View::Rooms),
        }
        true
    }),
    key(
        Everywhere,
        "ctrl+d",
        "Dismiss the shown problem",
        |app| !app.notices.problems.is_empty(),
        |app, _| {
            app.notices.problems.remove(0);
            true
        },
    ),
    key(
        Everywhere,
        "ctrl+l",
        "Lock or unlock",
        |app| app.model.status.as_ref().is_some_and(|s| s.pin_set),
        |app, _| {
            app.toggle_lock();
            true
        },
    ),
    key(Everywhere, "ctrl+r", "Reconnect now", always, |app, _| {
        app.link.retry();
        true
    }),
    told(Everywhere, "ctrl++ ctrl+-", "Larger or smaller", always),
    key(Everywhere, "? f1", "This list", always, |app, _| {
        open_help(app)
    }),
    key(
        Everywhere,
        "escape",
        "Close the window",
        acts::is_free,
        |app, ctx| {
            app.close(ctx);
            true
        },
    ),
    told(Writing, "enter", "Send", |app| app.opened_with().is_some()),
    told(Writing, "shift+enter", "New line", |app| {
        app.opened_with().is_some()
    }),
    told(
        Writing,
        "escape",
        "Leave the field. Letters are keys again",
        always,
    ),
];
