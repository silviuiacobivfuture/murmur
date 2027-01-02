//! The list of all keys, for what they do and for the help.

use super::{
    Binding, Does,
    Group::{self, Everywhere, Here, Writing},
    Run, acts, answer,
};
use crate::{
    actions::ACTIONS,
    app::{App, View},
    inbox::{self, Kind},
    overlays::{Overlay, finder::Finder},
    views::{
        find_here, messages, shared,
        way::moves::{self, Press},
        ways::Way,
    },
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
        run: Does::Run(run),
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
        run: Does::Nothing,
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
    blocks(app, &[Kind::Permission]) || shared::keys::may_answer(app)
}

fn asks_words(app: &App) -> bool {
    let kinds = [
        Kind::Approval,
        Kind::Question,
        Kind::Permission,
        Kind::Choice,
    ];
    blocks(app, &kinds) || shared::keys::may_answer(app)
}

fn is_talking(app: &App) -> bool {
    app.view == View::Messages && app.talk.selected.is_some()
}

fn searches(app: &App) -> bool {
    matches!(
        app.view,
        View::Messages | View::Clipboard | View::Settings | View::Log
    )
}

fn open_finder(app: &mut App, finder: Finder) -> bool {
    app.overlay = Some(Overlay::Finder(finder));
    true
}

/// All of them, in the order in which the help tells them.
pub fn all() -> impl Iterator<Item = Binding> {
    let actions = ACTIONS.iter().filter(|deed| !deed.keys.is_empty());
    let actions = actions.map(|deed| Binding {
        group: Everywhere,
        presses: deed.keys,
        about: deed.name,
        works: deed.may,
        run: Does::Deed(deed.run),
    });
    let first = FIRST.iter().copied();
    first.chain(actions).chain(LAST.iter().copied())
}

const FIRST: &[Binding] = &[
    key(Here, "j down", "Next in the list", always, |app, ctx| {
        answer::step(app, ctx, 1)
    }),
    key(Here, "k up", "The one before", always, |app, ctx| {
        answer::step(app, ctx, -1)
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
    told(Here, "1–9", "At a question of Claude: choose", |app| {
        blocks(app, &[Kind::Choice]) || shared::keys::may_answer(app)
    }),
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
        |app| app.opened_with().is_some() || app.view == View::Person,
        |app, _| {
            match app.view {
                View::Person => app.persons.focus = true,
                _ => app.talk.focus = true,
            }
            true
        },
    ),
    key(
        Here,
        "r",
        "Reply to the marked message, or the last one",
        is_talking,
        |app, ctx| acts::on_message(app, ctx, Way::Reply),
    ),
    key(Here, "y", "Copy it", is_talking, |app, ctx| {
        acts::on_message(app, ctx, Way::Copy)
    }),
    key(
        Here,
        "e",
        "Change it, while it waits or after it failed",
        is_talking,
        |app, ctx| acts::on_message(app, ctx, Way::Edit),
    ),
    key(Here, "m", "More for it", is_talking, acts::more),
    key(
        Here,
        "menu shift+f10",
        "The menu of the marked agent or chat",
        always,
        |app, ctx| app.open_marked_menu(ctx),
    ),
    key(
        Here,
        "m",
        "Move the marked task",
        moves::is_marked,
        |app, ctx| moves::press(app, ctx, Press::Menu),
    ),
    key(
        Here,
        "alt+right",
        "Move it to the next stage",
        moves::is_marked,
        |app, ctx| moves::press(app, ctx, Press::On),
    ),
    key(
        Here,
        "alt+left",
        "Move it back",
        moves::is_marked,
        |app, ctx| moves::press(app, ctx, Press::Back),
    ),
    key(Here, "f", "Search in this chat", is_talking, |app, _| {
        find_here::open(app)
    }),
    key(Here, "g", "To the newest message", is_talking, |app, _| {
        messages::to_newest(app)
    }),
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
        "Find anything",
        |app| !searches(app),
        |app, _| open_finder(app, Finder::go_to()),
    ),
    key(
        Here,
        "alt+down",
        "Next chat",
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
    key(Here, "alt+o", "Attach files", is_talking, acts::attach),
    key(Here, "ctrl+o", "", is_talking, acts::attach),
    // It comes as an event of its own, which the view takes.
    told(Here, "ctrl+c", "Copy the chosen item", |app| {
        app.view == View::Clipboard
    }),
    key(Here, "escape", "Back", acts::has_way_back, |app, _| {
        if !find_here::close(app) {
            app.go_back();
        }
        true
    }),
    told(Everywhere, "1–9 ctrl+1–9", "Open a view", always),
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
        "Find anything, and do it",
        always,
        |app, _| open_finder(app, Finder::go_to()),
    ),
];

const LAST: &[Binding] = &[
    // Those of earlier versions. The browser needs them, so the page has them not.
    key(Everywhere, "ctrl+n", "", always, |app, _| {
        open_finder(app, Finder::write())
    }),
    key(
        Everywhere,
        "ctrl+d",
        "",
        |app| !app.notices.problems.is_empty(),
        |app, _| {
            app.notices.problems.remove(0);
            true
        },
    ),
    key(
        Everywhere,
        "ctrl+l",
        "",
        |app| app.model.status.as_ref().is_some_and(|s| s.pin_set),
        |app, _| {
            app.toggle_lock();
            true
        },
    ),
    key(Everywhere, "ctrl+r", "", always, |app, _| {
        app.link.retry();
        true
    }),
    key(Everywhere, "s", "Choose a room", always, |app, _| {
        // In herdr there is no list of rooms above the navigation.
        match app.rooms().len() > 1 && !app.herdr.is_open {
            true => app.asked.rooms = true,
            false => app.go(View::Rooms),
        }
        true
    }),
    told(Everywhere, "ctrl++ ctrl+-", "Larger or smaller", always),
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
