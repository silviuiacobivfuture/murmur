//! The guide and the README must match the program.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::{fs, path::PathBuf};

use common::World;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Every page of the guide, and the README.
fn texts() -> Vec<(String, String)> {
    let folder = fs::read_dir(root().join("docs/guide")).unwrap();
    let mut paths: Vec<_> = folder.map(|entry| entry.unwrap().path()).collect();
    paths.push(root().join("README.md"));
    let read = |path: PathBuf| {
        (
            path.display().to_string(),
            fs::read_to_string(&path).unwrap(),
        )
    };
    paths.into_iter().map(read).collect()
}

#[tokio::test]
async fn every_page_can_be_read_in_the_program() {
    let files = fs::read_dir(root().join("docs/guide")).unwrap().count() - 1;
    let mut world = World::new();
    assert_eq!(world.alone(&["docs", "--json"]).await, 0);
    let pages = world.json();
    let pages = pages.as_array().unwrap();
    assert_eq!(pages.len(), files, "a page is missing in PAGES");
    let index = fs::read_to_string(root().join("docs/guide/README.md")).unwrap();
    for page in pages {
        let topic = page["topic"].as_str().unwrap();
        assert!(index.contains(&format!("({topic}.md)")), "{topic}");
        let mut world = World::new();
        world.env.width = Some(60);
        assert_eq!(world.alone(&["docs", topic]).await, 0, "{topic}");
        let shown = world.out.text();
        assert!(!shown.contains("```") && !shown.contains("\n#"), "{shown}");
        // Code is never broken, everything else fits.
        let is_code = |line: &str| {
            line.starts_with("  ") && page["text"].as_str().unwrap().contains(line.trim())
        };
        let long = shown
            .lines()
            .find(|l| l.chars().count() > 60 && !is_code(l) && !l.contains("https://"));
        assert_eq!(long, None, "{topic}");
    }
}

#[tokio::test]
async fn a_word_leads_to_the_pages_about_it() {
    let mut world = World::new();
    assert_eq!(world.alone(&["docs"]).await, 0);
    assert!(world.out.text().contains("  start      Install"));
    let mut world = World::new();
    assert_eq!(world.alone(&["docs", "PIN"]).await, 0);
    assert!(
        world.out.text().contains("  security  "),
        "{}",
        world.out.text()
    );
    let mut world = World::new();
    assert_eq!(world.alone(&["docs", "zebra"]).await, 1);
    assert!(world.err.text().contains("docs.unknown"));
}

/// Commands that the binary adds, which its own tests cover.
const ELSEWHERE: [&str; 11] = [
    "copy",
    "paste",
    "ui",
    "hotkeys",
    "config",
    "plugin",
    "update",
    "claude",
    "bar",
    "version",
    "uninstall",
];

/// Splits as a shell does, as far as the examples need it.
fn words(line: &str) -> Vec<String> {
    let mut words = vec![String::new()];
    let mut quoted = false;
    for c in line.chars() {
        match c {
            '"' => quoted = !quoted,
            '|' | '#' if !quoted => break,
            ' ' if !quoted => words.push(String::new()),
            c => words.last_mut().unwrap().push(c),
        }
    }
    words.retain(|word| !word.is_empty());
    words
}

#[test]
fn every_command_in_the_examples_exists() {
    let mut checked = 0;
    for (name, text) in texts() {
        for block in text.split("```").skip(1).step_by(2) {
            for line in block.lines().map(str::trim) {
                let start = line.strip_prefix("$ ").unwrap_or(line);
                // After a pipe as well.
                let Some(at) = start
                    .find("murmur ")
                    .filter(|at| *at == 0 || start[..*at].ends_with("| "))
                else {
                    continue;
                };
                let words = words(&start[at..]);
                if ELSEWHERE.contains(&words[1].as_str()) {
                    continue;
                }
                if let Err(error) = murmur_cli::check(&words) {
                    panic!("{name}: {line}\n{error}");
                }
                checked += 1;
            }
        }
    }
    assert!(checked > 40, "only {checked} commands were found");
}
