//! Templates for a room: to use, to delete, and as files.
// The stand-in for the daemon needs a Unix socket.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use eframe::egui::{Key, Modifiers};
use murmur_proto::{Request, RoomAsk, Template, TemplateFrom};
use support::{
    look::{SIZE, shows},
    managed,
    stage::Stage,
};

fn managing() -> Stage {
    let mut state = support::people::shared();
    managed::managed(&mut state.status);
    support::settings::own_only(&mut state.status);
    Stage::new(Some(state), SIZE)
}

#[test]
fn a_template_says_what_it_replaces_and_is_used_after_a_yes() {
    let mut stage = managing();
    stage.room("home");
    stage.pick("Use a template", "build");
    shows(
        &stage,
        &[
            "Use the template build?",
            "This is replaced:",
            "agents, projects and messages",
            "Made for",
        ],
    );
    stage.reach("Use it");
    let used = stage.seen().into_iter().any(|one| {
        matches!(one, Request::Room(RoomAsk::UseTemplate { template, .. }) if template.as_str() == "build")
    });
    assert!(used);
    stage.wait_for("Makes something new and tries it.");
    stage.reach("Delete the template coffee");
    stage.click("Delete");
    let deleted = |one: &Request| matches!(one, Request::Room(RoomAsk::DeleteTemplate { .. }));
    assert!(stage.seen().iter().any(deleted));
}

#[test]
fn a_template_goes_to_a_file_and_comes_from_one() {
    let folder = tempfile::tempdir().unwrap();
    let mut stage = managing();
    stage.view("Settings");
    stage.reach("Change");
    stage.press(Modifiers::COMMAND, Key::A);
    stage.write(&format!("{}/", folder.path().display()));
    stage.reach("Use this folder");
    stage.room("home");
    for name in [
        "murmur-template-coffee.json",
        "murmur-template-coffee-2.json",
    ] {
        stage.pick("Save a template as a file", "coffee");
        stage.wait_for("Saved the template coffee as a file");
        assert!(folder.path().join(name).exists(), "{name}");
    }
    let file = folder.path().join("murmur-template-coffee.json");
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(Template::read(&text).is_ok() && !text.contains("by_human"));

    // It is shown in full, and a second one with this name says what is lost.
    let saved = |stage: &Stage| {
        let all = stage.seen().into_iter();
        all.filter_map(|one| match one {
            Request::Room(RoomAsk::SaveTemplate {
                from: TemplateFrom::File(template),
                replace,
            }) => Some((template.name.to_string(), replace)),
            _ => None,
        })
        .collect::<Vec<_>>()
    };
    let add = |stage: &mut Stage, name: &str| {
        stage.reach("Add from a file");
        stage.wait_for(name);
        stage.click_on(name);
    };
    std::fs::write(
        folder.path().join("a.json"),
        text.replace("coffee", "garden"),
    )
    .unwrap();
    add(&mut stage, "a.json");
    stage.wait_for("Save the template garden?");
    shows(
        &stage,
        &[
            "It is from a file:",
            "Say what you change before you begin.",
            "1 reviewer",
        ],
    );
    assert!(saved(&stage).is_empty());
    stage.click("Save");
    add(&mut stage, "murmur-template-coffee.json");
    stage.wait_for("Replace your template coffee?");
    shows(&stage, &["Your template coffee is lost."]);
    stage.click("Replace");
    let expected = [("garden".to_owned(), false), ("coffee".to_owned(), true)];
    assert_eq!(saved(&stage), expected);

    // One that is no template is refused as in a terminal.
    std::fs::write(folder.path().join("b.json"), "PK\u{3}").unwrap();
    add(&mut stage, "b.json");
    stage.wait_for("it is no JSON file with the fields of a template");
    assert_eq!(saved(&stage).len(), 2);
}
