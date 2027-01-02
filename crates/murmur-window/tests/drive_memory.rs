//! The `CLAUDE.md` files of an agent, and its skills.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use eframe::egui::Key;
use murmur_proto::{ClaudeChange, DriveAsk, MemoryFile, Request};
use support::{
    data,
    look::{SIZE, shows},
    stage::Stage,
};

const AGENT: &str = "api-refactor@desk";

fn typed(command: &str, size: (f32, f32), title: &str) -> Stage {
    let mut stage = Stage::new(Some(data::busy()), size);
    stage.ctrl(Key::N);
    stage.write(AGENT);
    stage.key(Key::Enter);
    stage.wait_for("Usage of api-refactor@desk.");
    stage.write(command);
    stage.key(Key::Enter);
    stage.wait_for(title);
    stage
}

fn saved(stage: &Stage) -> Vec<(ClaudeChange, bool)> {
    let all = stage.seen().into_iter();
    all.filter_map(|request| match request {
        Request::Drive(DriveAsk::Change {
            change,
            sure: true,
            password,
            ..
        }) => Some((*change, password.is_some())),
        _ => None,
    })
    .collect()
}

#[test]
fn a_file_is_changed_with_the_password_and_the_text_stays_until_then() {
    for size in [SIZE, (360.0, 740.0)] {
        let mut stage = typed("/memory", size, "CLAUDE.md: api-refactor@desk");
        stage.wait_for("There is no such file");
        stage.reach("Open: CLAUDE.md of this folder");
        stage.wait_for("/home/ann/shop/CLAUDE.md");
        stage.reach("CLAUDE.md of this folder");
        stage.write("More. ");
        // Closed without a wish to lose it.
        stage.key(Key::Escape);
        stage.wait_until_gone("Go on");
        stage.act("More for api-refactor@desk", "CLAUDE.md");
        stage.wait_for("There is no such file");
        stage.reach("Open: CLAUDE.md of this folder");
        stage.wait_for("This is your text from before. It is not saved yet.");
        stage.reach("Go on");
        stage.wait_for("Save CLAUDE.md of this folder?");
        assert!(saved(&stage).is_empty());
        stage.reach("Murmur password");
        stage.write("the password");
        stage.reach("Save it");
        stage.wait_for("CLAUDE.md of this folder is saved.");
        let all = saved(&stage);
        let [(ClaudeChange::PutMemory { file, text, over }, true)] = &all[..] else {
            panic!("{} changes", all.len());
        };
        assert_eq!(*file, MemoryFile::Project);
        assert!(text.0.contains("More. ") && text.0.contains("Use tabs."));
        assert_eq!(over.as_deref(), Some("10"));
    }
}

#[test]
fn a_skill_goes_into_the_chat_and_does_not_run() {
    let mut stage = typed("/skills", SIZE, "Skills and commands: api-refactor@desk");
    stage.wait_for("Your own");
    shows(&stage, &["/release", "From a plugin", "From Claude Code"]);
    stage.reach("Put /release into the chat");
    stage.wait_until_gone("Skills and commands: ");
    assert!(stage.holds("/release "));
    let ran = |request: &Request| matches!(request, Request::Drive(DriveAsk::Run { .. }));
    assert!(!stage.seen().iter().any(ran));
}
