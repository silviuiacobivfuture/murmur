//! murmur alone chooses who leads a room. This fails if a way to choose, start, replace or
//! remove a lead comes back, as a command, a request, a menu or a text.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::{
    fs,
    path::{Path, PathBuf},
};

use common::World;

/// What a button, a menu, a question or a guide said for it.
const WORDS: [&str; 20] = [
    "choose the lead",
    "change the lead",
    "choose a lead",
    "choose who leads",
    "choose another agent as lead",
    "who leads next",
    "which one leads",
    "start a new lead",
    "start the lead",
    "make it the lead",
    "make this agent the lead",
    "nobody for now",
    "without a lead on purpose",
    "waiting for the lead",
    "becomes the lead when you",
    "has no lead until you",
    "lead --start",
    "lead --wait",
    "lead --on",
    "--next nobody",
];

/// The requests of older programs, and the only files that may know them: those that read
/// them and say no.
const REQUESTS: [&str; 4] = ["SetLead", "StartLead", "WaitForLead", "NextLead"];
const READERS: [&str; 15] = [
    "murmur-proto/src/change.rs",
    "murmur-proto/src/change/map.rs",
    "murmur-proto/src/leading.rs",
    "murmur-proto/src/lib.rs",
    "murmur-proto/src/request.rs",
    "murmur-proto/src/rules.rs",
    "murmur-proto/src/typed.rs",
    "murmur-engine/src/change_check.rs",
    "murmur-engine/src/past/words.rs",
    "murmur-daemon/src/dispatch.rs",
    "murmur-daemon/src/requests.rs",
    "murmur-cli/src/commands/changes/facts.rs",
    "murmur-cli/src/commands/messages/news.rs",
    "murmur-window/src/views/changes.rs",
    "murmur-window/src/views/changes/",
];

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn files(folder: &Path, endings: &[&str], found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        let name = path.to_string_lossy().into_owned();
        if path.is_dir() {
            if !["/target", "/node_modules", "/tests"]
                .iter()
                .any(|end| name.ends_with(end))
            {
                files(&path, endings, found);
            }
        } else if endings.iter().any(|end| name.ends_with(end)) {
            found.push(path);
        }
    }
}

/// Where such words are about something else: the router chooses who gets a message, and
/// the history tells what was done with an older version.
const ALLOWED: [(&str, &str); 3] = [
    ("router/router.md", "choose the lead"),
    ("route/choice.rs", "choose the lead"),
    ("past/words.rs", "start a new lead"),
];

/// The code of a program, without its comments and its tests.
fn said(place: &str, text: &str) -> String {
    if place.ends_with(".md") || place.ends_with(".json") {
        return text.to_owned();
    }
    let text = text.split("#[cfg(test)]").next().unwrap();
    let lines = text.lines();
    let lines = lines.filter(|line| !line.trim_start().starts_with("//"));
    lines.collect::<Vec<_>>().join("\n")
}

/// The words of `WORDS` in a text, also over the end of a line.
fn found(text: &str) -> Vec<&'static str> {
    let text = text.replace("\\\n", " ").to_lowercase();
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let all = WORDS.iter().filter(|word| text.contains(**word));
    all.copied().collect()
}

#[test]
fn no_screen_and_no_guide_offers_a_choice() {
    let root = root();
    let mut all = vec![root.join("README.md")];
    files(&root.join("docs/guide"), &[".md"], &mut all);
    files(&root.join("plugin"), &[".md", ".json"], &mut all);
    files(
        &root.join("crates"),
        &[".rs", ".js", ".html", ".md"],
        &mut all,
    );
    assert!(all.len() > 500, "{}", all.len());
    let mut wrong = Vec::new();
    for path in all {
        let text = fs::read_to_string(&path).unwrap();
        let place = path.to_string_lossy().replace('\\', "/");
        let mut words = found(&said(&place, &text));
        words.retain(|word| {
            let mut all = ALLOWED.iter();
            !all.any(|(file, allowed)| place.ends_with(file) && allowed == word)
        });
        if !words.is_empty() {
            wrong.push(format!("{place}: {words:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn no_program_sends_such_a_request() {
    let mut all = Vec::new();
    files(&root().join("crates"), &[".rs", ".js"], &mut all);
    let mut wrong = Vec::new();
    for path in all {
        let place = path.to_string_lossy().replace('\\', "/");
        let text = fs::read_to_string(&path).unwrap();
        let knows = REQUESTS.iter().any(|name| {
            // `Change::StartLead` has the same name, and is only in old entries.
            text.replace("Change::StartLead", "").contains(name)
        });
        let sends = ["set_orchestrator", "start_orchestrator", "'dismiss-lead'"];
        let sends = place.contains("/page/") && sends.iter().any(|name| text.contains(name));
        if sends || knows && !READERS.iter().any(|one| place.contains(one)) {
            wrong.push(place);
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[tokio::test]
async fn the_command_only_shows() {
    let mut world = World::new();
    world
        .run(&["lead", "--help"], |_| murmur_proto::Reply::Done)
        .await;
    let help = world.out.text() + &world.err.text();
    assert!(help.contains("--notes"), "{help}");
    for gone in ["--start", "--wait", "--folder", "AGENT@MACHINE"] {
        assert!(!help.contains(gone), "{gone}: {help}");
    }
}

#[test]
fn a_choice_is_found() {
    assert_eq!(found("Choose\n  the lead"), ["choose the lead"]);
    assert_eq!(found("\"Start a \\\n   new lead\""), ["start a new lead"]);
    assert!(found("murmur chooses the lead. Who leads?").is_empty());
}
