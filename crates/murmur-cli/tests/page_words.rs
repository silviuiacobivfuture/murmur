//! No machine is the main one any more, and a device needs no code. So nobody reads the
//! words of before 0.9, except in an old log and in the hint for an old command.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::{
    fs,
    path::{Path, PathBuf},
};

use murmur_cli::explanations;

/// What a Human or an agent would read.
const WORDS: [&str; 16] = [
    "main machine",
    "murmur main",
    "standing in for",
    "another one stands in",
    "takeover",
    "web pair",
    "web revoke",
    "pairing",
    "paired",
    "unpaired",
    "pair a phone",
    "pair the phone",
    "pair a new",
    "new leads start",
    "start new leads",
    "lead --on",
];

/// What the code called it.
const NAMES: [&str; 4] = ["main_role", "mainrole", "take_over_main", "takeover"];

/// Where they have to stay: the end of the file's name, and what the line contains.
const ALLOWED: [(&str, &str); 14] = [
    // Readers of an old log.
    ("commands/messages/roles.rs", "became the main machine"),
    ("commands/messages/roles.rs", "new leads start on"),
    ("commands/messages/roles.rs", "the main machine"),
    ("past/words.rs", "main machine"),
    ("past/words.rs", "new leads start on"),
    // The hint for an old command.
    ("commands/web.rs", "there is no main machine any more"),
    ("error/page.rs", "there is no main machine any more"),
    ("guide/web.md", "`murmur web move` replaces `murmur main`"),
    // The protocol between two machines, which has nothing to do with the page.
    ("murmur-pair/", ""),
    // A field that the files of older versions have, and nobody sees.
    ("murmur-web/src/phones.rs", ""),
    // The comment about the entries of before 0.9.
    ("docs/ARCHITECTURE.md", "**Before 0.9**"),
    // These two say what is not there any more.
    ("explain/", "before 0.9"),
    ("explain/", "no code any more"),
    ("tests/page_words.rs", ""),
];

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// All files below a folder with one of these endings, without what was built.
fn files(folder: &Path, endings: &[&str]) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        let name = path.to_string_lossy().into_owned();
        if path.is_dir() {
            if !name.ends_with("/target") && !name.ends_with("/node_modules") {
                found.extend(files(&path, endings));
            }
        } else if endings.iter().any(|ending| name.ends_with(ending)) {
            found.push(path);
        }
    }
    found.sort();
    found
}

fn is_allowed(place: &str, line: &str) -> bool {
    let place = place.replace('\\', "/");
    let mut all = ALLOWED.iter();
    all.any(|(file, part)| place.contains(file) && line.contains(part))
}

/// The lines with one of the words, as a word of its own. Texts wrap anywhere, so a line
/// is read together with the next one.
fn old(place: &str, text: &str, words: &[&str]) -> Vec<String> {
    let lines: Vec<_> = text.lines().map(str::trim).collect();
    let mut wrong = Vec::new();
    for (at, line) in lines.iter().enumerate() {
        let next = lines.get(at + 1).copied().unwrap_or_default();
        let both = format!("{} {next}", line.trim_end_matches('\\').trim_end());
        let low = both.to_lowercase();
        let found = |word: &&&str| {
            let mut all = low.match_indices(**word);
            all.any(|(start, _)| {
                let is_letter = |c: Option<char>| c.is_some_and(char::is_alphabetic);
                start <= line.len()
                    && !is_letter(low[..start].chars().next_back())
                    && !is_letter(low[start + word.len()..].chars().next())
            })
        };
        if let Some(word) = words.iter().find(found)
            && !is_allowed(place, &both)
        {
            wrong.push(format!("{place}: “{word}” in: {line}"));
        }
    }
    wrong
}

/// The texts in Rust code: whatever is between quotes and has a space.
fn sentences(code: &str) -> String {
    let code = code.split("#[cfg(test)]").next().unwrap();
    let code = code.replace("\\\"", "'").replace("'\"'", "");
    let lines = code.lines();
    let lines = lines.filter(|line| !line.trim_start().starts_with("//"));
    let code = lines.collect::<Vec<_>>().join("\n");
    let quoted = code.split('"').skip(1).step_by(2);
    let texts: Vec<_> = quoted.filter(|text| text.contains(' ')).collect();
    texts.join("\n\n")
}

/// What is between the tags of a picture.
fn drawn(svg: &str) -> String {
    let parts = svg.split('<').filter_map(|part| part.split_once('>'));
    parts
        .map(|(_, text)| text.trim())
        .collect::<Vec<_>>()
        .join(" ")
}

fn assert_none(wrong: &[String]) {
    assert!(wrong.is_empty(), "old words:\n{}", wrong.join("\n"));
}

#[test]
fn the_guide_the_page_and_the_plugin_have_no_main_machine() {
    let root = root();
    let mut all = vec![root.join("README.md"), root.join("docs/ARCHITECTURE.md")];
    all.extend(files(&root.join("docs/guide"), &[".md"]));
    all.extend(files(&root.join("docs/images"), &[".svg"]));
    all.extend(files(&root.join("plugin"), &[".md", ".json"]));
    let page = root.join("crates/murmur-web/page");
    all.extend(files(&page, &[".js", ".html", ".css"]));
    assert!(all.len() > 80, "{}", all.len());
    let mut wrong = Vec::new();
    for path in &all {
        let place = path.to_string_lossy();
        let text = fs::read_to_string(path).unwrap();
        let text = if place.ends_with(".svg") {
            drawn(&text)
        } else {
            text
        };
        wrong.extend(old(&place, &text, &WORDS));
    }
    assert_none(&wrong);
}

#[test]
fn what_programs_say_has_no_main_machine() {
    let mut wrong = Vec::new();
    let mut texts = 0;
    for path in files(&root().join("crates"), &[".rs"]) {
        let place = path.to_string_lossy().into_owned();
        if !place.replace('\\', "/").contains("/src/") {
            continue;
        }
        let text = sentences(&fs::read_to_string(&path).unwrap());
        texts += text.lines().count();
        wrong.extend(old(&place, &text, &WORDS));
    }
    assert!(texts > 3_000, "{texts}");
    for entry in explanations() {
        let text = format!("{} {}", entry.meaning, entry.steps.join(" "));
        let place = format!("explain/{}", entry.code);
        wrong.extend(old(&place, &text, &WORDS));
    }
    assert_none(&wrong);
}

/// Also in the code, so that nobody builds on what is gone.
#[test]
fn the_code_has_no_such_role() {
    let all = files(&root().join("crates"), &[".rs", ".js", ".mjs", ".toml"]);
    assert!(all.len() > 500, "{}", all.len());
    let mut wrong = Vec::new();
    for path in all {
        let place = path.to_string_lossy().into_owned();
        let text = fs::read_to_string(&path).unwrap();
        let lines = text.lines().enumerate();
        wrong.extend(
            lines
                .filter(|(_, line)| {
                    let low = line.to_lowercase();
                    NAMES.iter().any(|name| low.contains(name)) && !is_allowed(&place, line)
                })
                .map(|(at, line)| format!("{place}:{}: {}", at + 1, line.trim())),
        );
    }
    assert_none(&wrong);
}

#[test]
fn an_old_word_is_found() {
    let found = |text: &str| old("a file", text, &WORDS).len();
    assert_eq!(found("desk is the main machine"), 1);
    assert_eq!(found("desk is the main\nmachine"), 1);
    assert_eq!(found("desk is the main \\\n   machine"), 1);
    assert_eq!(found("the domain machine"), 0);
    assert_eq!(found("Run `murmur web pair`"), 1);
    assert_eq!(found("a repaired file"), 0);
    let hint = "there is no main machine any more";
    assert!(old("src/commands/web.rs", hint, &WORDS).is_empty());
    assert_eq!(old("src/commands/other.rs", hint, &WORDS).len(), 1);
}
