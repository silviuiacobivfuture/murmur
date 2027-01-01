//! The layout herdr: how panes, tabs and workspaces are arranged, by every key.
//! What is in the panes is in `herdr_panes.rs`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use eframe::egui::{Event, Key, Modifiers, accesskit::Role, pos2};
use egui_kittest::kittest::Queryable;
use support::{
    data,
    herdr::{LARGE, open, opened, state},
    stage::Stage,
};

const SHIFT: Modifiers = Modifiers::SHIFT;

/// Where each pane is, in the hundredths of all of them.
fn boxes(stage: &Stage) -> Vec<[i32; 4]> {
    let all = stage.window.query_all_by_label_contains("Pane: ");
    let areas: Vec<_> = all.map(|node| node.rect()).collect();
    let whole = areas.iter().copied().reduce(|a, b| a.union(b)).unwrap();
    let part = |at: f32, all: f32| (at / all * 100.0).round() as i32;
    let relative = |area: &eframe::egui::Rect| {
        [
            part(area.left() - whole.left(), whole.width()),
            part(area.top() - whole.top(), whole.height()),
            part(area.width(), whole.width()),
            part(area.height(), whole.height()),
        ]
    };
    areas.iter().map(relative).collect()
}

fn tabs(stage: &Stage) -> Vec<String> {
    stage.names("Tab ")
}

/// What was asked of the daemon that does anything.
fn sent(stage: &Stage) -> usize {
    use murmur_proto::Request::{Inbox, MarkRead, Work};
    let only_reads = |r: &murmur_proto::Request| {
        support::look::reads(r) || matches!(r, Work(_) | Inbox | MarkRead { .. })
    };
    stage.seen().iter().filter(|r| !only_reads(r)).count()
}

/// A pane with the reviewer at the left, and beside it two others.
fn three() -> Stage {
    let mut stage = opened(state());
    stage.after(Key::V);
    stage.click_on("API refactor, api-refactor@desk, working");
    stage.after(Key::Minus);
    stage.click("docs, docs@desk, unknown");
    stage
}

#[test]
fn it_is_chosen_in_settings_or_go_to_and_there_is_always_a_way_back() {
    let mut stage = Stage::new(Some(state()), LARGE);
    stage.ctrl(Key::Num8);
    let choice = |stage: &mut Stage, name| {
        let choice = Role::RadioButton;
        let choice = stage.window.get_by_role_and_label(choice, name);
        choice.scroll_to_me();
        stage.settle();
        let choice = Role::RadioButton;
        let choice = stage.window.get_by_role_and_label(choice, name);
        choice.click();
        stage.settle();
    };
    choice(&mut stage, "herdr");
    assert_eq!(stage.panes(), ["Code reviewer, has the focus"]);
    stage.reopen();
    assert_eq!(stage.panes().len(), 1, "it is remembered");
    for way in 0..6 {
        match way {
            0 => stage.after(Key::Q),
            1 => {
                stage.click("Menu of murmur");
                stage.click("exit: back to murmur");
            }
            2 => {
                stage.ctrl(Key::K);
                stage.write("layout");
                stage.key(Key::Enter);
            }
            3 => {
                stage.after(Key::S);
                choice(&mut stage, "murmur");
            }
            4 => stage.click("Back to murmur"),
            _ => {
                stage.after(Key::S);
                stage.click("All settings of murmur");
                assert!(stage.shows("Find a setting"));
            }
        }
        assert!(stage.panes().is_empty(), "way {way}");
        stage.reopen();
        assert!(stage.panes().is_empty(), "way {way} is remembered");
        stage.ctrl(Key::K);
        stage.write("layout: herdr");
        assert!(stage.shows("Several agents side by side"));
        stage.key(Key::Enter);
        assert_eq!(stage.panes().len(), 1, "after way {way}");
    }
    assert_eq!(sent(&stage), 0);
}

#[test]
fn a_split_asks_which_agent_to_show_and_the_keys_move_the_focus() {
    let mut stage = opened(state());
    assert!(stage.shows("API refactor, api-refactor@desk, working, home"));
    assert!(stage.shows("docs, docs@desk, unknown, home"));
    assert!(stage.shows("workspace 1, home, 3 machines"));
    assert!(stage.shows("workspace 2, office, of ann, not yours"));

    stage.after(Key::V);
    assert_eq!(stage.panes(), ["Code reviewer", "empty, has the focus"]);
    assert!(stage.shows("Pane: empty"));
    // The first choice is who needs the Human and has no pane.
    stage.key(Key::Enter);
    let two = ["Code reviewer", "Frontend: settings page, has the focus"];
    assert_eq!(stage.panes(), two);

    let mut stage = three();
    let names = ["Code reviewer", "API refactor", "docs, has the focus"];
    assert_eq!(stage.panes(), names);
    assert_eq!(
        boxes(&stage),
        [[0, 0, 50, 100], [50, 0, 50, 50], [50, 50, 50, 50]]
    );
    let focus = |stage: &Stage| {
        let panes = stage.panes();
        let focused = panes.iter().find(|name| name.ends_with("focus")).unwrap();
        focused.split(',').next().unwrap().to_owned()
    };
    for (modifiers, key, expected) in [
        (Modifiers::NONE, Key::H, "Code reviewer"),
        (Modifiers::NONE, Key::ArrowRight, "API refactor"),
        (Modifiers::NONE, Key::J, "docs"),
        (Modifiers::NONE, Key::ArrowUp, "API refactor"),
        (Modifiers::NONE, Key::ArrowLeft, "Code reviewer"),
        (Modifiers::NONE, Key::L, "API refactor"),
        (Modifiers::NONE, Key::ArrowDown, "docs"),
        (Modifiers::NONE, Key::K, "API refactor"),
        (Modifiers::NONE, Key::Tab, "docs"),
        (Modifiers::NONE, Key::Tab, "Code reviewer"),
        (SHIFT, Key::Tab, "docs"),
    ] {
        stage.after_with(modifiers, key);
        assert_eq!(focus(&stage), expected, "{modifiers:?} {key:?}");
    }
    // The focus follows the pointer as well.
    stage.press_at(pos2(400.0, 300.0));
    stage.settle();
    assert_eq!(focus(&stage), "Code reviewer");
    assert_eq!(sent(&stage), 0);
}

#[test]
fn panes_are_swapped_zoomed_resized_and_closed() {
    let mut stage = three();
    let titles = |stage: &Stage| -> Vec<String> {
        let names = stage.panes().into_iter();
        names
            .map(|name| name.replace(", has the focus", ""))
            .collect()
    };
    for (key, expected) in [
        (Key::K, ["Code reviewer", "docs", "API refactor"]),
        (Key::J, ["Code reviewer", "API refactor", "docs"]),
        (Key::H, ["docs", "API refactor", "Code reviewer"]),
        (Key::L, ["Code reviewer", "API refactor", "docs"]),
    ] {
        stage.after_with(SHIFT, key);
        let mut expected = expected.map(str::to_owned).to_vec();
        let mut shown = titles(&stage);
        if key == Key::L {
            // Where it goes to the right depends on the longest border.
            expected.sort();
            shown.sort();
        }
        assert_eq!(shown, expected, "{key:?}");
    }

    let mut stage = three();
    stage.after(Key::Z);
    assert_eq!(stage.panes(), ["docs, has the focus"]);
    assert!(stage.shows("Tab 1"));
    stage.after(Key::Z);
    assert_eq!(stage.panes().len(), 3);

    // The mode goes on until it is ended, and says so.
    stage.after(Key::R);
    assert!(stage.shows("RESIZE") && stage.shows("h/l width"));
    stage.key(Key::H);
    stage.key(Key::ArrowUp);
    assert_eq!(
        boxes(&stage),
        [[0, 0, 45, 100], [45, 0, 55, 45], [45, 45, 55, 55]]
    );
    stage.key(Key::L);
    stage.key(Key::J);
    assert_eq!(boxes(&stage)[2], [50, 50, 50, 50]);
    stage.key(Key::X);
    assert!(stage.shows("RESIZE"), "other keys do nothing");
    stage.key(Key::Escape);
    assert!(!stage.shows("RESIZE"));

    // A border can also be dragged.
    let borders = stage.window.get_all_by_label("Border between panes");
    let areas: Vec<_> = borders.map(|node| node.rect()).collect();
    let upright = areas.iter().find(|area| area.height() > area.width());
    let from = upright.unwrap().center();
    stage.window.drag_at(from);
    stage.window.step();
    stage.window.hover_at(from - eframe::egui::vec2(212.0, 0.0));
    stage.window.step();
    stage.window.drop_at(from - eframe::egui::vec2(212.0, 0.0));
    stage.settle();
    assert_eq!(boxes(&stage)[0], [0, 0, 30, 100]);

    // Closing is only for the view, and says so.
    stage.after(Key::X);
    assert_eq!(
        stage.panes(),
        ["Code reviewer", "API refactor, has the focus"]
    );
    assert!(stage.shows("Closed only the view"));
    assert_eq!(sent(&stage), 0);
}

#[test]
fn tabs_are_made_named_chosen_and_closed() {
    let mut stage = opened(state());
    assert_eq!(tabs(&stage), ["1"]);
    stage.after(Key::C);
    assert_eq!(stage.panes(), ["empty, has the focus"]);
    stage.key(Key::ArrowDown);
    stage.key(Key::Enter);
    assert_eq!(stage.panes(), ["API refactor, has the focus"]);
    stage.after_with(SHIFT, Key::T);
    assert!(stage.shows("rename tab"));
    stage.write("review");
    stage.key(Key::Enter);
    assert_eq!(tabs(&stage), ["1", "review"]);
    stage.after(Key::Num1);
    assert_eq!(stage.panes(), ["Code reviewer, has the focus"]);
    for (key, expected) in [
        (Key::N, "API refactor, has the focus"),
        (Key::N, "Code reviewer, has the focus"),
        (Key::P, "API refactor, has the focus"),
        (Key::Num9, "API refactor, has the focus"),
    ] {
        stage.after(key);
        assert_eq!(stage.panes(), [expected], "{key:?}");
    }
    stage.click("Tab 1");
    assert_eq!(stage.panes(), ["Code reviewer, has the focus"]);
    stage.click("New tab");
    assert_eq!(tabs(&stage).len(), 3);
    stage.after_with(SHIFT, Key::X);
    assert_eq!(tabs(&stage), ["1", "review"]);

    // The name can be taken away again.
    stage.after_with(SHIFT, Key::T);
    stage.ctrl(Key::A);
    stage.key(Key::Backspace);
    stage.click("↵ save");
    assert_eq!(tabs(&stage), ["1", "2"]);
    // A pane has a name of its own.
    stage.after_with(SHIFT, Key::P);
    stage.write("the api");
    stage.key(Key::Enter);
    assert_eq!(stage.panes(), ["the api, has the focus"]);

    // The last tab is replaced by an empty one.
    stage.after_with(SHIFT, Key::X);
    stage.after_with(SHIFT, Key::X);
    assert_eq!(
        (tabs(&stage).len(), stage.panes()),
        (1, vec!["empty, has the focus".into()])
    );
}

#[test]
fn keys_of_a_mode_never_reach_a_field_and_an_unknown_one_only_ends_it() {
    let mut stage = opened(state());
    stage.write("half ");
    assert!(stage.holds("half"));
    stage.press(Modifiers::CTRL, Key::B);
    assert!(stage.shows("PREFIX") && stage.shows("esc cancel"));
    // A real keyboard sends the letter as text as well.
    stage.window.event(Event::Text("y".into()));
    stage.settle();
    assert!(!stage.shows("PREFIX") && !stage.holds("y"));
    for key in [Key::Escape, Key::U, Key::Enter, Key::F5] {
        stage.after(key);
        assert!(!stage.shows("PREFIX"), "{key:?}");
        assert_eq!((stage.panes().len(), tabs(&stage).len()), (1, 1), "{key:?}");
    }
    stage.press(Modifiers::CTRL, Key::B);
    stage.window.event(Event::Paste("pasted".into()));
    stage.settle();
    assert!(!stage.shows("PREFIX") && !stage.holds("pasted"));
    // Then the field has the keyboard again, or still.
    stage.write("a message");
    assert!(stage.holds("half a message"));
    assert_eq!(sent(&stage), 0);

    // Everything in one frame: a mode, its key, and what was typed after it.
    let press = |key| Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    let mut prefix = press(Key::B);
    if let Event::Key { modifiers, .. } = &mut prefix {
        *modifiers = Modifiers::CTRL;
    }
    for event in [prefix, press(Key::V), Event::Text("v".into())] {
        stage.window.event(event);
    }
    stage.settle();
    assert_eq!(stage.panes().len(), 2);
    stage.key(Key::Enter);
    stage.after(Key::H);
    assert!(stage.holds("half a message"));
}

#[test]
fn the_arrangement_is_remembered_and_damage_ignored() {
    let mut stage = three();
    stage.after(Key::R);
    stage.key(Key::H);
    stage.key(Key::Enter);
    let before = (stage.panes(), boxes(&stage));
    stage.reopen();
    assert_eq!((stage.panes(), boxes(&stage)), before);
    let path = stage.folder.path().join("herdr.json");
    let kept = std::fs::read_to_string(&path).unwrap();
    for word in ["Earlier task", "Two greys", "reviewer@desk"] {
        assert!(!kept.contains(word), "{word}: {kept}");
    }
    for broken in [
        "",
        "{",
        "[]",
        r#"{"spaces":{"x":null}}"#,
        r#"{"width":"a"}"#,
    ] {
        stage.close();
        std::fs::write(&path, broken).unwrap();
        stage.settle();
        stage.settle();
        assert_eq!(stage.panes(), ["Code reviewer, has the focus"], "{broken}");
    }
}

#[test]
fn a_tab_holds_twelve_panes_and_the_window_every_size() {
    let mut stage = opened(state());
    for turn in 0..11 {
        stage.after(if turn % 2 == 0 { Key::V } else { Key::Minus });
    }
    assert_eq!(stage.panes().len(), 12);
    stage.after(Key::V);
    assert!(stage.shows("A tab has room for 12 panes"));
    assert_eq!(stage.panes().len(), 12);
    for size in [(240.0, 200.0), (601.0, 300.0), (1920.0, 1080.0)] {
        let mut stage = open(Some(state()), size, "light", |builder| builder);
        for key in [
            Key::V,
            Key::Minus,
            Key::B,
            Key::Z,
            Key::C,
            Key::Questionmark,
        ] {
            stage.after(key);
        }
        assert!(stage.shows("keybinds"), "{size:?}");
    }
    let mut stage = open(Some(data::empty()), LARGE, "dark", |builder| builder);
    assert!(stage.shows("No agent is enabled in this workspace yet."));
    stage.after(Key::V);
    assert_eq!(stage.panes().len(), 2);
}
