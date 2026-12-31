//! The guide and the explanations keep their sentences short, as `docs/STYLE.md` says.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::{fs, path::Path};

/// Words in one sentence.
const MOST: usize = 25;
/// Words in a sentence of a step.
const MOST_IN_STEP: usize = 20;

/// The paragraphs, list items and headings of a page, without code and tables.
fn parts(text: &str) -> Vec<String> {
    let mut parts = vec![String::new()];
    let mut in_code = false;
    for line in text.lines().map(str::trim) {
        if line.starts_with("```") {
            in_code = !in_code;
            parts.push(String::new());
            continue;
        }
        let mark = line.split(' ').next().unwrap();
        let is_number = mark
            .strip_suffix('.')
            .is_some_and(|number| number.parse::<u8>().is_ok());
        let is_new = line.is_empty() || line.starts_with('#') || mark == "-" || is_number;
        if in_code || line.starts_with('|') {
            continue;
        }
        if is_new {
            parts.push(String::new());
        }
        let line = if mark == "-" || is_number {
            &line[mark.len()..]
        } else {
            line
        };
        let part = parts.last_mut().unwrap();
        *part += " ";
        *part += line;
        if line.starts_with('#') {
            parts.push(String::new());
        }
    }
    parts
}

/// A command in backticks is one word.
fn without_code(part: &str) -> String {
    let pieces = part.split('`').enumerate();
    pieces
        .map(|(at, piece)| if at % 2 == 1 { "code" } else { piece })
        .collect()
}

fn too_long(text: &str) -> Vec<String> {
    longer_than(MOST, text)
}

fn longer_than(most: usize, text: &str) -> Vec<String> {
    let mut found = Vec::new();
    for part in parts(text) {
        let part = without_code(&part);
        let mut sentence = Vec::new();
        for word in part.split_whitespace() {
            sentence.push(word);
            let bare = word.trim_end_matches(['"', ')', '*']);
            if bare.ends_with(['.', '!', '?', ':']) {
                found.push(std::mem::take(&mut sentence).join(" "));
            }
        }
        found.push(sentence.join(" "));
    }
    found.retain(|sentence| sentence.split(' ').count() > most);
    found
}

#[test]
fn no_sentence_of_the_guide_is_too_long() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/guide");
    let mut wrong = Vec::new();
    for page in fs::read_dir(folder).unwrap() {
        let path = page.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let long = too_long(&fs::read_to_string(&path).unwrap());
        wrong.extend(long.iter().map(|sentence| format!("{name}: {sentence}")));
    }
    assert!(
        wrong.is_empty(),
        "more than {MOST} words:\n{}",
        wrong.join("\n")
    );
}

#[test]
fn no_sentence_of_an_explanation_is_too_long() {
    let mut wrong = Vec::new();
    for entry in murmur_cli::explanations() {
        let mut long = too_long(entry.meaning);
        let steps = entry.steps.iter();
        long.extend(steps.flat_map(|step| longer_than(MOST_IN_STEP, step)));
        wrong.extend(long.iter().map(|one| format!("{}: {one}", entry.code)));
    }
    assert!(
        wrong.is_empty(),
        "more than {MOST} words, or {MOST_IN_STEP} in a step:\n{}",
        wrong.join("\n")
    );
}

#[test]
fn a_long_sentence_is_found() {
    let words = |count: usize| vec!["word"; count].join(" ");
    assert!(too_long(&words(MOST)).is_empty());
    assert_eq!(too_long(&words(MOST + 1)).len(), 1);
    assert_eq!(longer_than(MOST_IN_STEP, &words(MOST_IN_STEP + 1)).len(), 1);
    assert_eq!(too_long(&format!("- {}\n  one more", words(MOST))).len(), 1);
    let two = format!("{}. {}", words(MOST), words(MOST));
    assert!(too_long(&two).is_empty());
    let code = format!("```\n{}\n```\n| {} |", words(40), words(40));
    assert!(too_long(&code).is_empty());
    assert!(too_long(&format!("Type `{}` now.", words(40))).is_empty());
}
