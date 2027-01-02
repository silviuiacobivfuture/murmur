//! Finding the way around, sizes, drops and the connection.
// The window needs i3, and its stand-in for the daemon a Unix socket.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

use eframe::egui::{DroppedFile, HoveredFile, Key, Modifiers, pos2};
use egui_kittest::kittest::Queryable;
use support::{State, data, stage::Stage};

const SIZE: (f32, f32) = (1120.0, 740.0);
const VIEWS: [&str; 7] = [
    "Inbox",
    "Agents",
    "Chats",
    "Log",
    "Clipboard",
    "Transfers",
    "Settings",
];

fn busy() -> Stage {
    Stage::new(Some(data::busy()), SIZE)
}

fn asked_to_close(stage: &Stage) -> bool {
    stage.wishes.lock().unwrap().close
}

#[test]
fn every_view_opens_by_key_at_every_size_with_and_without_data() {
    for size in [SIZE, (460.0, 620.0), (320.0, 240.0), (2560.0, 1440.0)] {
        for state in [data::busy(), data::empty()] {
            let mut stage = Stage::new(Some(state), size);
            for name in VIEWS {
                if size.1 < 300.0 {
                    // Too low for the switch between two views below the title.
                    stage.ctrl(Key::K);
                    stage.write(name);
                    stage.key(Key::Enter);
                } else {
                    stage.view(name);
                }
                assert!(stage.shows(name), "{name} at {size:?}");
            }
        }
    }
}

#[test]
fn help_opens_and_escape_closes_it_before_the_window() {
    let mut stage = busy();
    stage.key(Key::F1);
    assert!(stage.shows("Read how it works") && stage.shows("What the words mean"));
    assert!(stage.shows("Your password, and logging in"));
    // The hotkeys for other programs are apart from the window's own keys.
    assert!(stage.shows("Anywhere on this machine") && stage.shows("Super"));
    assert!(stage.shows("Here, in Inbox"));
    stage.window.key_press(Key::Escape);
    stage.window.step();
    assert!(!asked_to_close(&stage));
    stage.settle();
    assert!(!stage.shows("Open a view"));
    stage.window.key_press(Key::Escape);
    stage.window.step();
    assert!(asked_to_close(&stage));
}

#[test]
fn closing_with_unsent_text_asks_first() {
    let mut stage = busy();
    stage.ctrl(Key::Num2);
    stage.write("Half a thought");
    stage.key(Key::Escape);
    stage.window.key_press(Key::Escape);
    stage.window.step();
    assert!(!asked_to_close(&stage));
    stage.settle();
    assert!(stage.shows("not sent yet"));
}

#[test]
fn the_key_that_opens_a_dialog_does_nothing_in_it() {
    let mut stage = busy();
    let button = stage.window.get_by_label("New message");
    button.focus();
    stage.settle();
    stage.key(Key::Enter);
    assert!(stage.shows("Between agents"));
    stage.write("frontend@laptop");
    stage.key(Key::Enter);
    assert!(stage.shows("Write to Frontend: settings page"));
}

#[test]
fn the_window_connects_by_itself_once_the_daemon_runs() {
    let mut stage = Stage::new(None, SIZE);
    assert!(stage.shows("daemon.not_running"));
    assert!(stage.shows("murmur service start"));
    stage.daemon = Some(support::Fake::start(stage.socket(), data::busy()));
    stage.wait_for("Between agents");
    assert!(!stage.shows("daemon.not_running"));
}

#[test]
fn a_change_in_the_room_appears_by_itself() {
    let mut stage = busy();
    stage.ctrl(Key::Num6);
    stage.daemon.as_ref().unwrap().change(|state| {
        state.status.machines[0].agents[0].activity = "Writing the migration".into();
    });
    stage.wait_for("Writing the migration");
}

#[derive(Debug)]
struct Dropped(PathBuf);

impl DroppedFile for Dropped {
    fn path(&self) -> &std::path::Path {
        &self.0
    }

    fn bytes(&self) -> Result<Vec<u8>, String> {
        Err("the window never reads a dropped file".into())
    }
}

fn drop_files(stage: &mut Stage, at: eframe::egui::Pos2) -> PathBuf {
    let file = stage.folder.path().join("plan.md");
    std::fs::write(&file, "# Plan").unwrap();
    let dropped = file.clone();
    stage.window.hover_at(at);
    let input = stage.window.input_mut();
    input.hovered_files = vec![HoveredFile::default()];
    stage.window.step();
    let input = stage.window.input_mut();
    input.hovered_files.clear();
    input.dropped_files = vec![std::sync::Arc::new(Dropped(dropped))];
    stage.window.step();
    stage.window.input_mut().dropped_files.clear();
    stage.settle();
    file
}

#[test]
fn files_dropped_on_an_agent_are_attached_for_it() {
    let mut stage = busy();
    stage.ctrl(Key::Num6);
    let agent = stage
        .window
        .get_all_by_label_contains("Code reviewer, reviewer@desk")
        .next()
        .unwrap()
        .rect()
        .center();
    let file = drop_files(&mut stage, agent);
    assert!(stage.shows("Write to Code reviewer"));
    assert!(stage.shows("plan.md"));
    stage.key(Key::Enter);
    let sent = stage.seen().into_iter().any(|request| {
        matches!(request, murmur_proto::Request::Send { files, .. }
            if files == std::slice::from_ref(&file))
    });
    assert!(sent);
}

#[test]
fn files_dropped_elsewhere_ask_who_gets_them() {
    let mut stage = busy();
    drop_files(&mut stage, pos2(700.0, 690.0));
    stage.write("frontend@laptop");
    stage.key(Key::Enter);
    assert!(stage.shows("Write to Frontend: settings page"));
    assert!(stage.shows("plan.md"));
}

#[test]
fn the_clipboard_search_finds_old_items_and_copies() {
    let mut stage = busy();
    stage.ctrl(Key::Num7);
    stage.ctrl(Key::F);
    stage.write("journalctl");
    stage.settle();
    assert!(stage.shows("1 match"));
    stage
        .window
        .key_press_modifiers(Modifiers::NONE, Key::Enter);
    stage.window.step();
    let wishes = stage.wishes.lock().unwrap();
    assert_eq!(
        wishes.copied,
        ["ssh dev@build-box 'journalctl -u builder -n 200'"]
    );
}

/// The quickest of many frames, which other work on the machine disturbs least.
fn quickest(stage: &mut Stage) -> Duration {
    let frame = |_| {
        let start = Instant::now();
        stage.window.step();
        start.elapsed()
    };
    (0..60).map(frame).min().unwrap()
}

#[test]
fn thousands_of_items_stay_quick() {
    let few = data::busy();
    let mut many = data::busy();
    let more = many.history.clone();
    for round in 1..7_u64 {
        many.history.extend(more.iter().cloned().map(|mut item| {
            item.id.sequence += round * 1_000_000;
            item.timestamp.millis -= round * 40 * 24 * 3_600_000;
            item
        }));
    }
    assert!(many.history.len() > 18_000);
    let mut few = Stage::new(
        Some(State {
            history: few.history[..300].to_vec(),
            ..few
        }),
        SIZE,
    );
    let mut many = Stage::new(Some(many), SIZE);
    for key in [Key::Num1, Key::Num2, Key::Num7] {
        few.ctrl(key);
        many.ctrl(key);
        let (few, many) = (quickest(&mut few), quickest(&mut many));
        println!("{key:?}: {few:?} a frame with 300 items, {many:?} with 18,000");
        // A fixed limit would depend on the machine and on what else it does.
        assert!(many < few * 3 + Duration::from_millis(5), "{key:?}");
    }
}
