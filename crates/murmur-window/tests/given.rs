//! What the Human pastes into a message, and the cards of its files.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use std::sync::Arc;

use eframe::egui::{Color32, ColorImage, Event, Key, Modifiers};
use murmur_proto::Request;
use support::{
    chat,
    stage::{COPIED, Stage},
};

const SIZES: [(f32, f32); 2] = [(1120.0, 740.0), (360.0, 740.0)];

/// The chat with an agent, and the keys are in the field.
fn writing(size: (f32, f32)) -> Stage {
    let mut stage = Stage::new(Some(chat::chat()), size);
    stage.ctrl(Key::N);
    stage.write(chat::WITH);
    stage.key(Key::Enter);
    stage.write("Look");
    assert!(stage.holds("Look"), "the keys are in the field");
    stage
}

fn paste_picture(stage: &mut Stage) {
    let picture = ColorImage::filled([640, 360], Color32::from_rgb(40, 90, 200));
    stage.window.event(Event::PasteImage(Arc::new(picture)));
    stage.wait_for("Picture, 640 × 360");
}

fn sent(stage: &Stage) -> Option<(String, Vec<std::path::PathBuf>)> {
    stage.seen().into_iter().find_map(|request| match request {
        Request::Send { text, files, .. } => Some((text, files)),
        _ => None,
    })
}

#[test]
fn a_pasted_picture_is_shown_opened_and_sent() {
    for size in SIZES {
        let mut stage = writing(size);
        paste_picture(&mut stage);
        stage.reach("Open Picture");
        stage.wait_for("Show all of it");
        stage.key(Key::Escape);
        stage.settle();
        stage.click("Send");
        stage.settle();
        let (text, files) = sent(&stage).expect("it was sent");
        assert_eq!((text.as_str(), files.len()), ("Look", 1));
        let pasted = stage.folder.path().join("pasted");
        assert_eq!(files[0].parent(), Some(pasted.as_path()));
        assert!(files[0].exists(), "the daemon still has to read it");
    }
}

#[test]
fn removing_a_pasted_picture_deletes_it() {
    let mut stage = writing(SIZES[0]);
    paste_picture(&mut stage);
    stage.reach("Remove Picture");
    stage.settle();
    let pasted = stage.folder.path().join("pasted");
    assert_eq!(std::fs::read_dir(pasted).unwrap().count(), 0);
}

#[test]
fn a_very_long_text_is_a_file_and_can_go_back() {
    let mut stage = writing(SIZES[0]);
    let long = "a line of it\n".repeat(2000);
    stage.window.event(Event::Paste(long.clone()));
    stage.wait_for("Your text is long, so it is attached as a file");
    stage.wait_for("Text, 2000 lines");
    // The card and this line push the field up in the frames after the paste.
    stage.reach("Put it in the message");
    stage.settle();
    assert!(!stage.shows("Text, 2000 lines"));
    stage.click("Send");
    stage.settle();
    let (text, files) = sent(&stage).expect("it was sent");
    assert!(files.is_empty());
    assert_eq!(text, format!("Look{}", long.trim_end()));
}

#[test]
fn a_file_that_is_gone_stops_the_message_and_says_so() {
    let mut stage = writing(SIZES[0]);
    let file = stage.folder.path().join("notes.md");
    std::fs::write(&file, "one\ntwo\n").unwrap();
    let address = format!("file://{}", file.display());
    if cfg!(windows) {
        return;
    }
    stage.window.event(Event::Paste(address.clone()));
    stage.wait_for("Text, 2 lines, 8 B");
    stage.window.event(Event::Paste(address));
    stage.wait_for("This file is already attached");
    std::fs::remove_file(&file).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(2100));
    stage.wait_for("It is not there any more");
    stage.key(Key::Enter);
    stage.settle();
    assert_eq!(sent(&stage), None);
}

/// The toolkit says nothing if it finds neither a text nor a picture.
#[test]
fn copied_files_that_the_toolkit_does_not_know_are_attached() {
    let mut stage = writing(SIZES[0]);
    let come_up = |stage: &mut Stage| {
        let modifiers = Modifiers::COMMAND;
        stage.window.event_modifiers(
            Event::Key {
                key: Key::V,
                physical_key: None,
                pressed: false,
                repeat: false,
                modifiers,
            },
            modifiers,
        );
    };
    come_up(&mut stage);
    stage.wait_for("There is nothing on the clipboard that can be attached");
    let file = stage.folder.path().join("plan.txt");
    std::fs::write(&file, "x").unwrap();
    COPIED.lock().unwrap().push(file);
    come_up(&mut stage);
    stage.wait_for("Text, 1 line, 1 B");
}
