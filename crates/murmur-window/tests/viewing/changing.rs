//! Changing a file makes a new one: for the answer, or in the Human's folder.

use eframe::egui::{Event, Key, Modifiers};
use egui_kittest::kittest::Queryable;

use super::{SIZES, Test, WIDE, chatting, is_closed, looking_at, support, wait_until};
use support::stage::Stage;

pub const ALL: [Test; 7] = [
    ("a_changed_text_goes_into_the_answer", answer),
    ("a_copy_never_takes_the_place_of_another", copies),
    ("changes_are_not_lost_without_a_question", question),
    ("a_changed_table_keeps_its_other_rows", table),
    ("a_picture_gets_marks", picture),
    ("a_page_becomes_a_picture", page),
    ("a_file_of_the_message_is_opened_and_changed", own),
];

fn made(stage: &Stage, folder: &str, name: &str) -> Option<Vec<u8>> {
    std::fs::read(stage.folder.path().join(folder).join(name)).ok()
}

fn wait_for_file(stage: &mut Stage, folder: &str, name: &str) -> Vec<u8> {
    wait_until(stage, name, |stage| {
        made(stage, folder, name).is_some_and(|file| !file.is_empty())
    });
    stage.settle();
    made(stage, folder, name).unwrap()
}

/// Opens the editor of the file, and waits for what it has.
fn edit(stage: &mut Stage, until: &str) {
    stage.click("Edit");
    stage.wait_for(until);
    stage.settle();
}

fn answer() {
    for size in SIZES {
        let mut stage = looking_at(size, "plan.md", "The plan");
        edit(&mut stage, "Stop editing");
        assert!(stage.shows("Your changes make a new file"));
        stage.press(Modifiers::COMMAND, Key::A);
        stage.write("# Another plan");
        stage.click("Preview");
        stage.wait_for("Another plan");
        stage.click("Write");
        stage.click("Attach to answer");
        let file = wait_for_file(&mut stage, "pasted", "plan changed.md");
        assert_eq!(file, b"# Another plan");
        assert!(is_closed(&stage));
        // It is in the answer to that message.
        stage.wait_for("Open plan changed.md");
        assert!(stage.shows("It looks like this."));
    }
}

fn copies() {
    let mut stage = looking_at(WIDE, "notes.txt", "one line of words");
    edit(&mut stage, "Stop editing");
    stage.press(Modifiers::COMMAND, Key::A);
    stage.write("new");
    stage.click("Save a copy");
    assert_eq!(
        wait_for_file(&mut stage, "saves", "notes changed.txt"),
        b"new"
    );
    stage.wait_for("Saved notes changed.txt");
    assert!(!is_closed(&stage), "more can be changed");
    stage.click("The text");
    stage.press(Modifiers::COMMAND, Key::A);
    stage.write("newer");
    stage.click("Save a copy");
    assert_eq!(
        wait_for_file(&mut stage, "saves", "notes changed (2).txt"),
        b"newer"
    );
    assert_eq!(made(&stage, "saves", "notes changed.txt").unwrap(), b"new");
}

fn question() {
    for size in SIZES {
        let mut stage = looking_at(size, "notes.txt", "one line of words");
        edit(&mut stage, "Stop editing");
        stage.write("x");
        stage.key(Key::Escape);
        assert!(stage.shows("Your changes are not attached. Leave them?"));
        // The first Escape stays, and so does Enter.
        stage.key(Key::Enter);
        assert!(!stage.shows("Leave them?") && stage.shows("Stop editing"));
        // Nothing else takes the place of the viewer.
        stage.ctrl(Key::Num1);
        assert!(!is_closed(&stage));
        stage.ctrl(Key::Z);
        stage.key(Key::Escape);
        assert!(stage.shows("Edit") && !stage.shows("Stop editing"));
        edit(&mut stage, "Stop editing");
        stage.write("x");
        stage.click("Close");
        stage.click("Leave the changes");
        assert!(is_closed(&stage));
    }
}

fn table() {
    for size in SIZES {
        let mut stage = looking_at(size, "prices.csv", "Part 1");
        stage.click("Part 2");
        edit(&mut stage, "Stop editing");
        // The first Enter begins to write, and the second goes to the next row.
        stage.key(Key::Enter);
        stage.press(Modifiers::COMMAND, Key::A);
        stage.write("Screw, long");
        stage.key(Key::Enter);
        stage.click("Attach to answer");
        let file = wait_for_file(&mut stage, "pasted", "prices changed.csv");
        let file = String::from_utf8(file).unwrap();
        let mut rows = file.lines();
        assert_eq!(rows.nth(1), Some("Part 1,3,piece"));
        assert_eq!(rows.next(), Some("\"Screw, long\",6,piece"));
        assert_eq!(rows.count(), 298);
    }
}

/// Draws a line over the middle of the picture.
fn draw(stage: &mut Stage) {
    let picture = stage.window.get_by_label("The new picture");
    let middle = picture.rect().center();
    let button = |pos, pressed| Event::PointerButton {
        pos,
        button: eframe::egui::PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    stage.window.event(Event::PointerMoved(middle));
    stage.window.event(button(middle, true));
    stage.window.step();
    for step in 1..=10 {
        let to = middle + eframe::egui::vec2(6.0 * step as f32, 0.0);
        stage.window.event(Event::PointerMoved(to));
        stage.window.step();
    }
    let end = middle + eframe::egui::vec2(60.0, 0.0);
    stage.window.event(button(end, false));
    stage.settle();
}

fn picture() {
    for size in SIZES {
        let mut stage = looking_at(size, "login page.png", "480 × 300");
        edit(&mut stage, "The new picture");
        draw(&mut stage);
        stage.click("Attach to answer");
        let file = wait_for_file(&mut stage, "pasted", "login page changed.png");
        let picture = image::load_from_memory(&file).unwrap();
        assert_eq!((picture.width(), picture.height()), (480, 300));
        assert!(is_closed(&stage));
    }
}

fn page() {
    for size in SIZES {
        let mut stage = looking_at(size, "offer.pdf", "1 of 14");
        edit(&mut stage, "The new picture");
        draw(&mut stage);
        stage.click("Save a copy");
        let file = wait_for_file(&mut stage, "saves", "offer page 1 changed.png");
        let picture = image::load_from_memory(&file).unwrap();
        assert!(picture.height() > picture.width());
    }
}

fn own() {
    SIZES.into_iter().for_each(own_at);
}

fn own_at(size: (f32, f32)) {
    let mut stage = chatting(size);
    let file = stage.folder.path().join("todo.txt");
    std::fs::write(&file, "one\ntwo\n").unwrap();
    if cfg!(windows) {
        return;
    }
    stage
        .window
        .event(Event::Paste(format!("file://{}", file.display())));
    stage.wait_for("Open todo.txt. Text, 2 lines");
    stage.settle();
    stage.click_on("Open todo.txt");
    stage.wait_for("Edit");
    edit(&mut stage, "Stop editing");
    stage.press(Modifiers::COMMAND, Key::A);
    stage.write("three");
    stage.click("Attach to message");
    assert_eq!(
        wait_for_file(&mut stage, "pasted", "todo changed.txt"),
        b"three"
    );
    assert_eq!(std::fs::read(&file).unwrap(), b"one\ntwo\n");
    stage.wait_for("Open todo changed.txt");
}
