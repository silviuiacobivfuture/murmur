//! Runs the page's own scripts in Node, with a stand-in for the browser.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::process::Command;

fn run(script: &str) {
    let folder = env!("CARGO_MANIFEST_DIR");
    let run = Command::new("node")
        .arg(script)
        .current_dir(folder)
        .output();
    let output = match run {
        Ok(output) => output,
        // Building murmur does not need Node, but CI must not skip this.
        Err(error) if std::env::var_os("CI").is_none() => {
            eprintln!("skipped, because Node did not start: {error}");
            return;
        }
        Err(error) => panic!("Node did not start: {error}"),
    };
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{said}");
}

#[test]
fn the_page_never_offers_somebody_who_cannot_be_reached() {
    run("tests/page.mjs");
}

#[test]
fn what_waits_in_another_room_is_answered_from_home() {
    run("tests/home.mjs");
}

#[test]
fn a_phone_finds_the_machine_that_took_over() {
    run("tests/passes.mjs");
}

#[test]
fn a_key_never_answers_what_was_not_marked() {
    run("tests/keys.mjs");
}

#[test]
fn the_page_checks_names_as_the_program_does() {
    run("tests/names.mjs");
}

#[test]
fn an_agent_is_never_named_without_its_machine() {
    run("tests/who.mjs");
}

#[test]
fn the_shared_controls_do_what_they_say() {
    run("tests/gallery.mjs");
}
