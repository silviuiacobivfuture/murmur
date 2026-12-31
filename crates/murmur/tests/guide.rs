//! The guide in `docs/guide` leaves out no command of the program.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::{fs, path::Path, process::Command};

/// The part of the first help that a Human does not need.
const INSIDE: &str = "\nUsed by murmur itself";

fn help(words: &[&str]) -> String {
    let mut program = Command::new(env!("CARGO_BIN_EXE_murmur"));
    let program = program.args(words).arg("--help").env("NO_COLOR", "1");
    let output = program.output().unwrap();
    assert!(output.status.success(), "{words:?}");
    String::from_utf8(output.stdout)
        .unwrap()
        .replace("\r\n", "\n")
}

/// The names at the start of lines such as `  send  Send a message`.
fn names(lines: &str) -> Vec<String> {
    let entries = lines.lines().filter_map(|line| line.strip_prefix("  "));
    let names = entries.filter_map(|line| line.split(' ').next());
    names
        .filter(|name| !name.is_empty() && *name != "help")
        .map(String::from)
        .collect()
}

/// All commands that the help shows, such as `room new`.
fn commands() -> Vec<String> {
    let first = help(&[]);
    let (shown, _) = first.split_once(INSIDE).unwrap();
    let (_, shown) = shown.split_once("\nStart here\n").unwrap();
    let mut all = Vec::new();
    for name in names(shown) {
        // This one hands everything to Claude Code, also `--help`.
        if name != "claude" {
            let help = help(&[&name]);
            let below = help.split_once("\nCommands:\n").map_or("", |(_, all)| all);
            let below = below.split("\n\n").next().unwrap();
            all.extend(names(below).iter().map(|below| format!("{name} {below}")));
        }
        all.push(name);
    }
    all
}

fn guide() -> String {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/guide");
    let pages = fs::read_dir(folder).unwrap();
    let texts: Vec<_> = pages
        .map(|page| fs::read_to_string(page.unwrap().path()).unwrap())
        .collect();
    // A command can go over the end of a line.
    let text = texts.join("\n");
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn is_named(guide: &str, command: &str) -> bool {
    let whole = format!("murmur {command}");
    guide.match_indices(&whole).any(|(at, _)| {
        let next = guide[at + whole.len()..].chars().next();
        !next.is_some_and(|next| next.is_alphanumeric() || next == '-')
    })
}

#[test]
fn every_command_is_in_the_guide() {
    let commands = commands();
    assert!(commands.len() > 140, "{commands:?}");
    let guide = guide();
    let missing: Vec<_> = commands
        .iter()
        .filter(|command| !is_named(&guide, command))
        .collect();
    assert!(missing.is_empty(), "not in docs/guide: {missing:?}");
}

#[test]
fn a_longer_name_does_not_count() {
    assert!(is_named("Run `murmur room new`.", "room new"));
    assert!(!is_named("Run `murmur room newer`.", "room new"));
    assert!(!is_named("Run `murmur room new-one`.", "room new"));
}
