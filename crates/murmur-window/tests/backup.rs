//! Backups in the settings of the window, and a machine that is lost.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use eframe::egui::{Key, Modifiers};
use murmur_proto::{BackupAsk, Request, RestoreHow};
use support::{
    data::PASSWORD,
    look::{enabled, hides, shows},
    own::{
        self,
        backups::{ALONE, OLD, SECRET},
    },
    stage::Stage,
};

fn settings(tab: &str) -> Stage {
    let mut state = support::people::shared();
    own::calm(&mut state.status);
    let mut stage = Stage::new(Some(state), (1120.0, 5000.0));
    stage.setting(tab);
    stage.settle();
    stage
}

fn asked(stage: &Stage) -> Vec<BackupAsk> {
    let all = stage.seen().into_iter();
    let all = all.filter_map(|request| match request {
        Request::Backup(BackupAsk::Show) => None,
        Request::Backup(ask) => Some(ask),
        _ => None,
    });
    all.collect()
}

fn fill(stage: &mut Stage, name: &str, text: &str) {
    stage.reach(name);
    stage.press(Modifiers::COMMAND, Key::A);
    stage.write(text);
}

#[test]
fn a_backup_gets_a_password_of_its_own_and_says_what_is_in_it() {
    let mut stage = settings("This machine");
    shows(&stage, &["Automatic backups", "Backups on this machine"]);
    stage.click("Make a backup");
    fill(&mut stage, "New password of the backup", "short");
    fill(&mut stage, "Murmur password", PASSWORD);
    assert!(!enabled(&stage, "Make the backup"));
    fill(&mut stage, "New password of the backup", SECRET);
    fill(&mut stage, "The same again", "something else");
    shows(&stage, &["The two passwords differ"]);
    assert!(!enabled(&stage, "Make the backup"));
    fill(&mut stage, "The same again", SECRET);
    stage.click("With sent and received files");
    stage.click("Make the backup");
    stage.settle();
    let asked = asked(&stage);
    assert!(
        matches!(&asked[..], [BackupAsk::Make { file: None, files: true, secret, password }]
            if secret.0 == SECRET && password.0 == PASSWORD),
        "{asked:?}"
    );
    shows(
        &stage,
        &["The backup is ready", OLD, "It has 1 room, 40 log entries"],
    );
}

#[test]
fn a_restore_shows_everything_first_and_asks_about_machines_that_answer() {
    let mut stage = settings("This machine");
    stage.click("Choose a backup to bring back");
    fill(&mut stage, "Path of the backup on desk", OLD);
    fill(&mut stage, "Password of the backup", "a wrong one");
    stage.click("Show what is in it");
    stage.settle();
    shows(&stage, &["this is not the password of the backup"]);
    fill(&mut stage, "Password of the backup", SECRET);
    stage.click("Show what is in it");
    stage.settle();
    shows(
        &stage,
        &[
            "What is in the backup",
            "What it replaces on this machine",
            "Agents that stay away",
            "What it cannot bring back",
            "Some of your machines answer: laptop",
        ],
    );
    fill(&mut stage, "Murmur password of this machine", PASSWORD);
    assert!(!enabled(&stage, "Bring it back"));
    stage.click("They are lost");
    // Each has to be named before anything happens.
    assert!(!enabled(&stage, "Bring it back"));
    stage.click("laptop is lost");
    stage.click("Bring it back");
    stage.settle();
    let asked = asked(&stage);
    assert!(
        matches!(asked.last(), Some(BackupAsk::Restore { how: RestoreHow::Alone { lost }, .. })
            if lost.len() == 1 && lost[0].as_str() == "laptop"),
        "{asked:?}"
    );
    shows(
        &stage,
        &["The backup is back", "The state from before is in"],
    );
}

#[test]
fn a_restore_through_another_machine_needs_its_password() {
    let mut stage = settings("This machine");
    stage.click("Choose a backup to bring back");
    fill(&mut stage, "Path of the backup on desk", OLD);
    fill(&mut stage, "Password of the backup", SECRET);
    stage.click("Show what is in it");
    stage.settle();
    stage.click("Log in through them");
    fill(&mut stage, "Murmur password of this machine", PASSWORD);
    assert!(!enabled(&stage, "Bring it back"));
    fill(
        &mut stage,
        "Murmur password of the other machines",
        "the one of there",
    );
    stage.click("Bring it back");
    stage.settle();
    let asked = asked(&stage);
    assert!(
        matches!(asked.last(), Some(BackupAsk::Restore { how: RestoreHow::Through { password, .. }, .. })
            if password.0 == "the one of there"),
        "{asked:?}"
    );
}

#[test]
fn a_restore_without_other_machines_asks_nothing_about_them() {
    let mut stage = settings("This machine");
    stage.click("Choose a backup to bring back");
    fill(&mut stage, "Path of the backup on desk", ALONE);
    fill(&mut stage, "Password of the backup", SECRET);
    stage.click("Show what is in it");
    stage.settle();
    hides(&stage, &["Some of your machines answer"]);
    fill(&mut stage, "Murmur password of this machine", PASSWORD);
    assert!(enabled(&stage, "Bring it back"));
}

#[test]
fn a_lost_machine_says_what_only_it_has_and_then_the_password_is_a_question() {
    let mut stage = settings("Access");
    stage.click("This machine is lost: laptop");
    stage.settle();
    shows(
        &stage,
        &[
            "Is laptop lost?",
            "laptop is on now",
            "These rooms: garden",
            "What somebody who has it can still read",
        ],
    );
    assert!(!enabled(&stage, "It is lost"));
    fill(&mut stage, "Murmur password", PASSWORD);
    stage.click("It is lost");
    stage.settle();
    let asked = asked(&stage);
    assert!(
        matches!(&asked[..], [BackupAsk::LookLost { .. }, BackupAsk::Lost { machine, .. }]
            if machine.as_str() == "laptop"),
        "{asked:?}"
    );
    shows(&stage, &["laptop left all your machines and rooms"]);
    stage.click("Change the password");
    stage.settle();
    shows(&stage, &["Change your murmur password"]);
}

#[test]
fn a_restore_goes_through_an_address_that_was_typed() {
    let mut stage = settings("This machine");
    stage.click("Choose a backup to bring back");
    fill(&mut stage, "Path of the backup on desk", ALONE);
    fill(&mut stage, "Password of the backup", SECRET);
    stage.click("Show what is in it");
    stage.settle();
    fill(&mut stage, "Address of one of your machines", "100.64.0.9");
    fill(&mut stage, "Murmur password of this machine", PASSWORD);
    assert!(!enabled(&stage, "Bring it back"));
    fill(
        &mut stage,
        "Murmur password of the other machines",
        "the one of there",
    );
    stage.click("Bring it back");
    stage.settle();
    let asked = asked(&stage);
    assert!(
        matches!(asked.last(), Some(BackupAsk::Restore { how: RestoreHow::Through { through, .. }, .. })
            if through.to_string() == "100.64.0.9:47800"),
        "{asked:?}"
    );
}
