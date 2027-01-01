//! Files of every kind, looked at.

use eframe::egui::{Key, Modifiers};
use egui_kittest::kittest::{NodeT, Queryable};
use murmur_proto::Request;

use super::{PHONE, SIZES, Test, WIDE, is_closed, looking_at, support::stage::Stage, wait_until};

pub const ALL: [Test; 9] = [
    ("markdown_has_its_formats_and_its_text", markdown),
    ("words_are_found_in_every_text", found),
    ("a_cell_of_a_table_is_chosen", table),
    ("the_pages_of_a_pdf_are_drawn", pdf),
    ("a_picture_is_larger_and_smaller", picture),
    ("the_files_of_a_message_follow_each_other", follow),
    ("a_sound_goes_to_its_own_program", sound),
    ("what_cannot_be_shown_is_said", unknown),
    ("nothing_stays_on_the_disk", gone),
];

fn markdown() {
    for size in SIZES {
        let mut stage = looking_at(size, "plan.md", "The plan");
        assert!(stage.shows("Markdown, "), "{:?}", stage.names(""));
        assert!(stage.shows("File 1 of 9"));
        assert!(!stage.shows("**error codes**"));
        stage.click("Show its text");
        stage.wait_for("**error codes**");
        stage.click("Show its formats");
        wait_until(&mut stage, "the formats are back", |stage| {
            !stage.shows("**error codes**")
        });
        stage.key(Key::Escape);
        assert!(is_closed(&stage));
    }
}

fn found() {
    for (name, text, words, count) in [
        ("plan.md", "The plan", "codes", "1 of 4"),
        ("codes.rs", "Says what went wrong", "code", "1 of 7"),
        ("prices.csv", "Part 1", "Part 30", "1 of 2"),
    ] {
        for size in SIZES {
            let mut stage = looking_at(size, name, text);
            stage.ctrl(Key::F);
            stage.write(words);
            stage.wait_for(count);
            stage.key(Key::Enter);
            let next = count.replacen('1', "2", 1);
            assert!(stage.shows(&next), "{name}: {:?}", stage.names(" of "));
            stage.press(Modifiers::SHIFT, Key::Enter);
            assert!(stage.shows(count));
            stage.write("?");
            stage.wait_for("Not found");
            // The search closes first, and then the viewer.
            stage.key(Key::Escape);
            assert!(!stage.shows("Not found") && !is_closed(&stage));
            stage.key(Key::Escape);
            assert!(is_closed(&stage));
        }
    }
}

fn table() {
    for size in SIZES {
        let mut stage = looking_at(size, "prices.csv", "Part 1");
        assert!(stage.shows("301 rows"), "{:?}", stage.names(""));
        // Only what can be seen is drawn.
        assert!(!stage.shows("Part 299"));
        stage.click("Part 2");
        stage.wait_for("Row 3, “Name”");
        stage.key(Key::ArrowDown);
        stage.wait_for("Row 4, “Name”");
    }
}

fn pdf() {
    for size in SIZES {
        let mut stage = looking_at(size, "offer.pdf", "1 of 14");
        assert!(stage.shows("PDF") && stage.shows("14 pages"));
        wait_until(&mut stage, "the page is drawn", |stage| {
            let first = stage.window.get_by_label("Page 1");
            !first.accesskit_node().is_disabled()
        });
        stage.key(Key::End);
        stage.wait_for("14 of 14");
        stage.key(Key::Home);
        stage.wait_for("1 of 14");
    }
}

/// How large it is, as the foot says it.
fn much(stage: &Stage) -> Vec<String> {
    let all = stage.names("").into_iter();
    all.filter(|name| name.contains("Show all of it")).collect()
}

fn picture() {
    for size in SIZES {
        let mut stage = looking_at(size, "login page.png", "480 × 300");
        let first = much(&stage);
        stage.click("Larger");
        assert_ne!(much(&stage), first);
        stage.key(Key::Num0);
        assert_eq!(much(&stage), first);
        stage.key(Key::Plus);
        assert_ne!(much(&stage), first);
        // It is asked for in the size of the viewer, not of the chat.
        let seen = stage.seen();
        let side = |request: &Request| matches!(request, Request::Preview { side: 4096, .. });
        assert!(seen.iter().any(side));
    }
}

fn follow() {
    let mut stage = looking_at(WIDE, "plan.md", "The plan");
    stage.key(Key::ArrowRight);
    stage.wait_for("File 2 of 9");
    stage.wait_for("Says what went wrong");
    stage.key(Key::ArrowLeft);
    stage.key(Key::ArrowLeft);
    stage.wait_for("File 9 of 9");
    stage.wait_for("This file is empty.");
    stage.click("The next file");
    stage.wait_for("File 1 of 9");
    stage.click("Save");
    let is_save = |request: &Request| matches!(request, Request::SaveFile { folder, .. } if folder.ends_with("saves"));
    assert!(stage.seen().iter().any(is_save));
}

fn sound() {
    for size in SIZES {
        let mut stage = looking_at(size, "call.ogg", "This window cannot play a sound.");
        stage.click("Open in its program");
        wait_until(&mut stage, "it was opened", |stage| {
            !stage.wishes.lock().unwrap().opened.is_empty()
        });
        let opened = stage.wishes.lock().unwrap().opened.clone();
        assert!(opened[0].ends_with("call.ogg"), "{opened:?}");
    }
}

fn unknown() {
    let mut stage = looking_at(PHONE, "model.bin", "murmur cannot show this kind of file.");
    assert!(stage.shows("Save it, and open it in another program."));
    assert!(!stage.shows("Edit"));
    stage.key(Key::ArrowRight);
    stage.wait_for("one line of words");
}

fn gone() {
    let mut stage = looking_at(WIDE, "offer.pdf", "1 of 14");
    let viewed = stage.folder.path().join("viewed");
    let count = || std::fs::read_dir(&viewed).map_or(0, Iterator::count);
    assert_eq!(count(), 1);
    stage.key(Key::Escape);
    wait_until(&mut stage, "it is gone", |_| count() == 0);
}
