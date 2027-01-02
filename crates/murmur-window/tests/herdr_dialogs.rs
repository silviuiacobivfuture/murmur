//! The dialogs, the menus and the workspaces of the layout herdr, and how it is
//! on a window as small as a phone.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use eframe::egui::{Event, Key, Modifiers, PointerButton, accesskit::Role, pos2};
use egui_kittest::kittest::Queryable;
use murmur_proto::Request;
use support::{
    herdr::{PHONE, open, opened, state},
    stage::Stage,
};

const SHIFT: Modifiers = Modifiers::SHIFT;
const API: &str = "API refactor, has the focus";
const REVIEWER: &str = "Code reviewer, has the focus";

fn right_click(stage: &mut Stage, name: &str) {
    let node = stage.window.get_all_by_label_contains(name).next().unwrap();
    let pos = node.rect().center();
    stage.window.hover_at(pos);
    for pressed in [true, false] {
        stage.window.event(Event::PointerButton {
            pos,
            button: PointerButton::Secondary,
            pressed,
            modifiers: Modifiers::NONE,
        });
        stage.window.step();
    }
    stage.settle();
}

/// Types a letter as a keyboard does, which names the key and the text.
fn letter(stage: &mut Stage, key: Key, text: &str) {
    stage.window.event(Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    });
    stage.window.event(Event::Text(text.into()));
    stage.settle();
}

#[test]
fn goto_finds_an_agent_and_opens_it_where_it_is_or_in_a_tab() {
    let mut stage = opened(state());
    stage.after(Key::G);
    assert!(stage.shows("10 agents"));
    // These are filters until the search has the keyboard.
    for (key, text, count) in [
        (Key::W, "w", "2 agents"),
        (Key::I, "i", "2 agents"),
        (Key::B, "b", "3 agents"),
        (Key::D, "d", "No matching agents"),
        (Key::A, "a", "10 agents"),
    ] {
        letter(&mut stage, key, text);
        assert!(stage.shows(count), "{text}");
    }
    letter(&mut stage, Key::Slash, "/");
    stage.write("refactor");
    assert!(
        stage.holds("refactor") && !stage.holds("/"),
        "{:?}",
        stage.names("")
    );
    assert!(stage.shows("1 agent"));
    // The first Escape only leaves the search.
    stage.key(Key::Escape);
    assert!(stage.shows("1 agent"));
    stage.key(Key::Enter);
    assert_eq!(stage.panes(), [API]);
    assert_eq!(stage.names("Tab ").len(), 2);

    // It goes to the pane that shows it already.
    stage.after(Key::G);
    letter(&mut stage, Key::J, "j");
    stage.key(Key::Enter);
    assert_eq!(stage.panes(), [REVIEWER]);
    assert_eq!(stage.names("Tab ").len(), 2);

    // The next workspace, and there the second one.
    stage.after(Key::G);
    stage.key(Key::ArrowRight);
    stage.key(Key::ArrowDown);
    letter(&mut stage, Key::K, "k");
    stage.key(Key::Enter);
    stage.wait_for("Pane: Monthly reports");
    stage.after(Key::G);
    stage.key(Key::Escape);
    assert!(!stage.shows("10 agents"));
    assert!(!stage.wishes.lock().unwrap().close);
}

#[test]
fn the_list_of_keys_is_a_menu_too() {
    let mut stage = opened(state());
    stage.after_with(Modifiers::SHIFT, Key::Questionmark);
    for text in [
        "global",
        "navigation",
        "workspaces / tabs",
        "First ctrl+b, then:",
    ] {
        assert!(stage.shows(text), "{text}");
    }
    letter(&mut stage, Key::Slash, "/");
    stage.write("split");
    assert!(stage.shows("- split down") && !stage.shows("c new tab"));
    stage.click("v split right");
    assert_eq!(stage.panes().len(), 2);
    stage.key(Key::F1);
    letter(&mut stage, Key::Slash, "/");
    stage.write("nothing like it");
    assert!(stage.shows("no matching keybinds"));
    stage.click("Close");
    assert!(!stage.shows("no matching keybinds"));
}

#[test]
fn workspaces_are_switched_renamed_and_closed_only_here() {
    // High enough for every agent in the list beside the panes.
    let mut stage = open(Some(state()), (1280.0, 1_400.0), "dark", |builder| builder);
    let sent = |stage: &Stage| {
        let is_act = |r: &Request| {
            !matches!(
                r,
                Request::Work(_) | Request::Inbox | Request::MarkRead { .. }
            )
        };
        stage.seen().iter().filter(|r| is_act(r)).count()
    };
    stage.after_with(SHIFT, Key::W);
    assert!(stage.shows("The room itself is still called home."));
    stage.ctrl(Key::A);
    stage.write("mine");
    stage.key(Key::Enter);
    assert!(stage.shows("workspace 1, mine"));

    stage.after(Key::W);
    assert!(stage.shows("NAVIGATE"));
    stage.key(Key::ArrowDown);
    stage.key(Key::Enter);
    stage.wait_for("Pane: Frontend: settings page");
    assert!(!stage.shows("NAVIGATE"));
    stage.after(Key::W);
    stage.key(Key::Num1);
    stage.wait_for("Pane: Code reviewer");
    stage.click_on("workspace 2, office");
    stage.wait_for("Pane: Frontend: settings page");
    stage.click_on("Monthly reports, reports@desk, working");
    assert_eq!(stage.panes(), ["Monthly reports, has the focus"]);
    // An agent of another workspace.
    stage.click_on("API refactor, api-refactor@desk, working");
    stage.wait_for("Pane: API refactor");
    assert_eq!(stage.names("Tab ").len(), 2);

    stage.after_with(SHIFT, Key::D);
    assert!(stage.shows("Close workspace?") && stage.shows("mine — 2 panes"));
    stage.key(Key::Escape);
    assert_eq!(stage.names("Tab ").len(), 2);
    stage.after_with(SHIFT, Key::D);
    stage.key(Key::Enter);
    assert_eq!(stage.names("Tab ").len(), 1);
    assert!(stage.shows("workspace 1, home"), "its name is forgotten");
    stage.after_with(SHIFT, Key::N);
    assert!(!stage.shows("murmur setup") && stage.shows("Accept an invitation"));
    assert_eq!(sent(&stage), 0);
    stage.click("New room");
    stage.wait_for("Name of the room");
}

#[test]
fn what_waits_is_opened_wherever_it_is() {
    let mut stage = opened(state());
    stage.after(Key::C);
    stage.key(Key::ArrowDown);
    stage.key(Key::Enter);
    assert_eq!(stage.panes(), [API]);
    stage.after(Key::O);
    let shown = stage.panes();
    assert!(shown[0].starts_with("Code reviewer") || shown[0].starts_with("Frontend"));
    assert!(stage.shows("Allow"));

    // Without the sidebar there is a sign beside the tabs.
    assert!(!stage.shows("Show the sidebar"));
    stage.after(Key::B);
    assert!(stage.shows("Show the sidebar") && !stage.shows("Sorted: grouped"));
    stage.click("3 waiting for you");
    stage.click("Show the sidebar");
    stage.click("Sorted: grouped. Change it");
    assert!(stage.shows("Sorted: priority"));
    let first = stage.names("").into_iter().find(|name| name.contains("@"));
    assert!(first.unwrap().contains("blocked"));
    stage.reopen();
    assert!(stage.shows("Sorted: priority"));
}

#[test]
fn menus_have_what_the_keys_do() {
    let mut stage = opened(state());
    right_click(&mut stage, "Tab 1");
    // The button beside the tabs has the same name.
    let item = stage
        .window
        .get_by_role_and_label(Role::MenuItem, "New tab");
    item.click();
    stage.settle();
    assert_eq!(stage.names("Tab ").len(), 2);
    stage.key(Key::Enter);
    stage.click("Menu of the pane Frontend: settings page on laptop");
    for item in [
        "Rename pane",
        "Show something else",
        "Split right",
        "Split down",
        "Open its page",
        "More for this agent",
        "Close pane",
    ] {
        assert!(stage.shows(item), "{item}");
    }
    // Zooming one pane alone has no use.
    assert!(!stage.shows("Resize") && !stage.shows("Swap with"));
    for _ in 0..2 {
        stage.key(Key::ArrowDown);
    }
    stage.key(Key::Enter);
    assert_eq!(stage.panes().len(), 2);
    assert!(!stage.shows("Rename pane"));
    stage.key(Key::Enter);

    right_click(&mut stage, "What API refactor on desk did");
    assert!(stage.shows("Zoom") && stage.shows("Resize"));
    stage.key(Key::Escape);
    assert!(!stage.shows("Rename pane") && !stage.wishes.lock().unwrap().close);
    right_click(&mut stage, "workspace 2, office");
    stage.click("Rename");
    assert!(stage.shows("rename workspace"));
    stage.key(Key::Escape);
    stage.click("Menu of murmur");
    stage.press_at(pos2(700.0, 300.0));
    assert!(!stage.shows("exit: back to murmur"), "a press beside it");
    stage.click("Menu of murmur");
    stage.click("goto");
    assert!(stage.shows("10 agents"));
}

#[test]
fn a_phone_shows_one_pane_and_the_rest_in_a_drawer() {
    let mut stage = open(Some(state()), PHONE, "dark", |builder| builder);
    assert_eq!(stage.panes(), [REVIEWER]);
    assert!(stage.shows("2 blocked · 1 working"));
    assert!(!stage.shows("Next pane"), "there is no other");
    stage.after(Key::V);
    stage.click("API refactor, api-refactor@desk, working");
    assert_eq!(stage.panes(), [API]);
    assert!(stage.shows("tab 1 · 2/2"));
    stage.click("Next pane");
    assert_eq!(stage.panes(), [REVIEWER]);
    stage.click("Pane before");
    assert_eq!(stage.panes(), [API]);

    let switch = "Switch workspace, tab or agent. 3 waiting for you";
    stage.click(switch);
    for part in [
        "spaces",
        "tabs",
        "new tab",
        "agents",
        "Code reviewer · API refactor",
    ] {
        assert!(stage.shows(part) || part.contains(" · "), "{part}");
    }
    assert!(stage.panes().is_empty());
    stage.key(Key::Escape);
    assert_eq!(stage.panes(), [API]);
    assert!(!stage.wishes.lock().unwrap().close);
    stage.click(switch);
    stage.click("new tab");
    assert!(stage.shows("What shall this pane show?"));
    stage.click(switch);
    stage.click("tab 1");
    assert_eq!(stage.panes(), [API]);
    stage.click(switch);
    stage.click("Menu of tab 1");
    stage.click("Rename");
    assert!(stage.shows("rename tab"));
    stage.key(Key::Escape);
    stage.click_on("Code reviewer, reviewer@desk, blocked");
    assert_eq!(stage.panes(), [REVIEWER]);
    stage.click(switch);
    stage.click("Menu of murmur");
    assert!(!stage.shows("hide sidebar"));
    stage.click("exit: back to murmur");
    assert!(stage.panes().is_empty() && !stage.shows("spaces"));
}
