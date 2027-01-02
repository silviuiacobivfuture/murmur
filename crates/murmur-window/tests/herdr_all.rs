//! Whatever the usual layout of the window can do, the layout herdr can do too. The
//! lists are those of the window: its views, its actions and its keys. So something new
//! is tested here by itself.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use std::{fs, path::Path};

use eframe::egui::{Key, Modifiers};
use murmur_window::{App, View};
use support::{
    herdr::{LARGE, PHONE, open, opened, state},
    stage::Stage,
};

/// Is always there while this layout is open.
const WAY_OUT: &str = "Back to murmur";

fn app(stage: &mut Stage) -> &mut App {
    stage.window.state_mut().as_mut().unwrap()
}

fn go(stage: &mut Stage, view: View) {
    app(stage).open_view(view);
    stage.settle();
}

/// The usual layout and herdr with the same state and the same open view.
fn both(view: View) -> [Stage; 2] {
    let mut both = [Stage::new(Some(state()), LARGE), opened(state())];
    for stage in &mut both {
        go(stage, view);
    }
    both
}

/// Those that need something to be about. A new view has to be put here or in
/// `View::ALL`, or this does not build.
fn others() -> Vec<View> {
    let is_listed = |view: View| match view {
        View::Home
        | View::Agents
        | View::Messages
        | View::Clipboard
        | View::Transfers
        | View::Settings
        | View::Rooms
        | View::Machines
        | View::Log
        | View::Tasks => true,
        View::Machine
        | View::More
        | View::Work
        | View::Task
        | View::Plane
        | View::Guide
        | View::Search
        | View::Text
        | View::Shared
        | View::Person
        | View::Router => false,
    };
    assert!(View::ALL.into_iter().all(is_listed));
    // The work and a machine are opened with whom they are about. A task, a person and a
    // borrowed room go back to their list without one.
    vec![
        View::More,
        View::Plane,
        View::Guide,
        View::Search,
        View::Text,
        View::Router,
    ]
}

#[test]
fn every_view_opens_in_a_pane_and_herdr_stays() {
    for size in [LARGE, PHONE] {
        let mut stage = open(Some(state()), size, "dark", |builder| builder);
        let agent = stage.panes();
        for view in View::ALL.into_iter().chain(others()) {
            go(&mut stage, view);
            let name = format!("{}, has the focus", view.name());
            assert_eq!(app(&mut stage).on_screen().0, view);
            let panes = stage.panes();
            assert!(
                panes.contains(&name) || view == View::Messages,
                "{name}: {panes:?} at {size:?}"
            );
            assert!(stage.shows(WAY_OUT), "{name} at {size:?}");
        }
        assert_eq!(stage.names("Tab ").len(), if size == LARGE { 2 } else { 0 });
        stage.after(Key::Num1);
        assert_eq!(stage.panes(), agent, "the agent has its tab");
        stage.open_work("reviewer@desk");
        assert_eq!(stage.panes(), ["Work: Code reviewer, has the focus"]);
    }
}

#[test]
fn the_sidebar_the_menu_and_an_empty_pane_list_every_view() {
    let mut stage = opened(state());
    stage.after(Key::M);
    for view in View::ALL {
        assert!(stage.shows(view.name()), "{} in the menu", view.name());
    }
    stage.key(Key::Escape);
    stage.after(Key::V);
    for view in View::ALL {
        assert!(stage.shows(view.name()), "{} in a pane", view.name());
    }
    stage.press_line("Machines");
    let panes = ["Code reviewer", "Machines, has the focus"];
    assert_eq!(stage.panes(), panes);
    // The same pane has the next one, and the way back leads to the one before.
    stage.after(Key::I);
    assert_eq!(stage.panes()[1], "Inbox, has the focus");
    stage.click("Hide the views");
    assert!(stage.shows("Show the views"));
    stage.reopen();
    assert!(stage.shows("Show the views"));
    assert_eq!(stage.panes()[1], "Inbox, has the focus");
}

#[test]
fn every_action_of_the_finder_does_the_same() {
    let [mut usual, mut herdr] = both(View::Home);
    let (deeds, _) = app(&mut usual).deeds_and_keys();
    assert!(deeds.len() > 15);
    for deed in deeds {
        let mut results = Vec::new();
        for stage in [&mut usual, &mut herdr] {
            go(stage, View::Home);
            stage.ctrl(Key::K);
            stage.write(deed);
            assert!(stage.shows(deed), "{deed}");
            stage.key(Key::Enter);
            results.push(app(stage).on_screen());
            if app(stage).on_screen().1 {
                stage.key(Key::Escape);
            }
        }
        assert_eq!(results[0], results[1], "{deed}");
        assert!(herdr.shows(WAY_OUT), "{deed} leaves herdr");
    }
}

/// Such as `ctrl+shift+tab`.
fn key_of(press: &str) -> Option<(Modifiers, Key)> {
    let mut modifiers = Modifiers::NONE;
    let (before, name) = press.rsplit_once('+').unwrap_or(("", press));
    for one in before.split('+').filter(|one| !one.is_empty()) {
        modifiers |= match one {
            "ctrl" => Modifiers::COMMAND,
            "alt" => Modifiers::ALT,
            "shift" => Modifiers::SHIFT,
            _ => return None,
        };
    }
    let found = Key::ALL
        .iter()
        .find(|key| key.name().to_lowercase() == name)
        .copied();
    found
        .or_else(|| Key::from_name(name))
        .map(|key| (modifiers, key))
}

#[test]
fn every_key_of_the_window_works_in_a_view() {
    let [mut usual, mut herdr] = both(View::Agents);
    let (_, keys) = app(&mut usual).deeds_and_keys();
    // The first locks and the second connects again. Escape closes the window.
    let keys = keys.into_iter().filter(|key| {
        let is_apart = ["l", "ctrl+l", "ctrl+r", "alt+r", "escape"].contains(key);
        // In herdr there is no list of rooms above the navigation.
        !is_apart && *key != "s"
    });
    for key in keys {
        let Some((modifiers, pressed)) = key_of(key) else {
            continue;
        };
        let mut results = Vec::new();
        for stage in [&mut usual, &mut herdr] {
            go(stage, View::Agents);
            // An arrow marked something else before, since only one has lines above it.
            stage
                .window
                .ctx
                .memory_mut(|memory| memory.stop_text_input());
            stage.press(modifiers, pressed);
            results.push(app(stage).on_screen());
            if app(stage).on_screen().1 {
                stage.key(Key::Escape);
            }
        }
        assert_eq!(results[0], results[1], "{key}");
        assert!(herdr.shows(WAY_OUT), "{key} leaves herdr");
    }
}

#[test]
fn beside_an_agent_letters_are_typed_and_alt_is_for_the_window() {
    let mut stage = opened(state());
    for (key, text) in [(Key::N, "n"), (Key::Num2, "2")] {
        stage.window.key_press(key);
        stage.write(text);
    }
    assert!(stage.holds("n2"));
    assert_eq!(app(&mut stage).on_screen(), (View::Home, false));
    stage.press(Modifiers::ALT, Key::N);
    assert!(stage.shows("New message"));
    stage.key(Key::Escape);
    stage.ctrl(Key::Num5);
    assert_eq!(stage.panes(), ["Rooms, has the focus"]);
    assert_eq!(stage.names("Tab ").len(), 2);
}

#[test]
fn of_two_views_one_is_open_and_both_are_kept() {
    let mut stage = opened(state());
    go(&mut stage, View::Settings);
    stage.after(Key::V);
    stage.press_line("Machines");
    assert_eq!(stage.panes(), ["Settings", "Machines, has the focus"]);
    assert!(stage.shows("One view is open at a time") && !stage.shows("Find a setting"));
    stage.click("Open Settings here");
    assert_eq!(stage.panes(), ["Settings, has the focus", "Machines"]);
    assert!(stage.shows("Find a setting"));
    stage.reopen();
    assert_eq!(stage.panes(), ["Settings, has the focus", "Machines"]);
    assert!(stage.shows("Find a setting"));
    // Who leaves herdr stays where they were.
    stage.after(Key::Q);
    assert!(stage.panes().is_empty() && stage.shows("Find a setting"));
}

#[test]
fn beside_the_inbox_no_card_is_there_twice() {
    let mut stage = opened(state());
    let before = stage.count("Allow once");
    stage.after(Key::V);
    stage.press_line("Inbox");
    assert_eq!(stage.panes(), ["Code reviewer", "Inbox, has the focus"]);
    assert!(stage.shows("Answer it in the Inbox beside this pane"));
    assert!(stage.count("Allow once") <= before.max(1));
}

/// Where the code outside of `herdr/` may ask which layout is open, and how often. Each
/// is a way in which herdr could lack something, so a new one needs a reason.
const ASKS: [(&str, usize); 9] = [
    ("app.rs", 1),
    // There no chat shows a command that ran, so it is said.
    ("driving/doing.rs", 1),
    ("going.rs", 1),
    ("inbox/read.rs", 1),
    ("keys/list.rs", 1),
    ("overlays/finder.rs", 1),
    ("shell.rs", 1),
    ("top.rs", 1),
    ("work/mod.rs", 1),
];

fn count(folder: &Path, root: &Path, found: &mut Vec<(String, usize)>) {
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            if path.file_name().unwrap() != "herdr" {
                count(&path, root, found);
            }
            continue;
        }
        let text = fs::read_to_string(&path).unwrap();
        let asks = text.matches("herdr.is_open").count();
        let leaves = text.matches("set_layout(Layout::Murmur").count();
        if asks + leaves > 0 {
            let name = path.strip_prefix(root).unwrap();
            let name = name.to_string_lossy().replace('\\', "/");
            found.push((name, asks + leaves));
        }
    }
}

#[test]
fn nothing_else_of_the_window_asks_for_the_layout() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut found = Vec::new();
    count(&root, &root, &mut found);
    found.sort();
    let known: Vec<_> = ASKS.map(|(name, count)| (name.to_owned(), count)).into();
    assert_eq!(found, known, "use `has_view` and `go` instead");
}
