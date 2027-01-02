//! What a Human or an agent reads says "room" and "lead". Before 0.4.0 these were
//! "session" and "orchestrator", and a session is now only one of Claude Code. Until
//! 0.4 a room also had teams, which are gone.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::{
    fs,
    path::{Path, PathBuf},
};

use common::{World, daemon, status};
use murmur_cli::{commands, explanations};

/// How far from "session" the word Claude may be, in bytes.
const NEAR: usize = 90;

/// Where the old words have to stay: the end of the file's name, and what the line
/// contains.
const ALLOWED: [(&str, &str); 17] = [
    // How the page reads the names that the server keeps for older machines.
    ("page/net.js", "const NEW_NAMES ="),
    ("machine/afar-edit.js", "request: 'create_room', session:"),
    ("page/passes.js", "sessionStorage"),
    ("page/rooms.js", "sessionStorage"),
    // Nobody but a lead gets the name that it had.
    ("page/naming.js", "const isReserved ="),
    // What a room of 0.4 had is said once more where it still counts.
    ("views/changes.js", "kept: `A team that"),
    ("views/why.rs", "A team that {agent}"),
    ("guide/approvals.md", "**Coming from 0.4 with teams?**"),
    // Claude Code calls its hooks so.
    ("hooks/hooks.json", "SessionStart"),
    ("hooks/hooks.json", "SessionEnd"),
    ("hooks/hooks.json", "session-start"),
    ("hooks/hooks.json", "session-end"),
    // Never shown, or only by the desktop.
    ("check/judge.rs", "no graphical session"),
    ("hotkeys/portal.rs", "session"),
    ("src/seats.rs", "murmur session name"),
    // Made from names, and never shown.
    ("limits/used.rs", "{session} {}"),
    ("src/hook.rs", "cross-session-message"),
];

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// All files below a folder with one of these endings.
fn files(folder: &Path, endings: &[&str]) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        let name = path.to_string_lossy().into_owned();
        if path.is_dir() {
            found.extend(files(&path, endings));
        } else if endings.iter().any(|ending| name.ends_with(ending)) {
            found.push(path);
        }
    }
    found.sort();
    found
}

/// The lines of a text that use an old word in its old meaning.
fn old_words(place: &str, text: &str) -> Vec<String> {
    let low = text.to_ascii_lowercase();
    let is_wrong = |at: usize, word: &str| {
        let (from, to) = (at.saturating_sub(NEAR), low.len().min(at + NEAR));
        let near = String::from_utf8_lossy(&low.as_bytes()[from..to]);
        // Lines end anywhere, in code with a backslash.
        let words = near.split(|c: char| c.is_whitespace() || c == '\\');
        let words: Vec<_> = words.filter(|word| !word.is_empty()).collect();
        let near = words.join(" ");
        let is_other = near.contains("claude") || near.contains("desktop session");
        match word {
            "session" => !is_other,
            // Other agents are teammates, whatever they work on.
            // The group of a message is a field of this name in the log.
            "team" => {
                let (before, after) = (&low[..at], &low[at + word.len()..]);
                let is_field = before.ends_with('.') || after.starts_with(':');
                !after.starts_with("mate") && !before.ends_with('s') && !is_field
            }
            _ => true,
        }
    };
    let mut wrong = Vec::new();
    for word in ["orchestrator", "session", "team"] {
        for (at, _) in low
            .match_indices(word)
            .filter(|(at, _)| is_wrong(*at, word))
        {
            let start = low[..at].rfind('\n').map_or(0, |end| end + 1);
            let end = low[at..].find('\n').map_or(low.len(), |end| at + end);
            let line = &text[start..end];
            let is_allowed = ALLOWED
                .iter()
                .any(|(file, part)| place.ends_with(file) && line.contains(part));
            if !is_allowed {
                wrong.push(format!("{place}: {}", line.trim()));
            }
        }
    }
    wrong
}

fn assert_none(wrong: &[String]) {
    assert!(wrong.is_empty(), "old words:\n{}", wrong.join("\n"));
}

/// The texts in Rust code: whatever is between quotes and has a space.
fn sentences(code: &str) -> String {
    let code = code.split("#[cfg(test)]").next().unwrap();
    let code = code.replace("\\\"", "'").replace("'\"'", "");
    let lines = code.lines().filter(|line| {
        let line = line.trim_start();
        !line.starts_with("//")
    });
    let code = lines.collect::<Vec<_>>().join("\n");
    let quoted = code.split('"').skip(1).step_by(2);
    let texts: Vec<_> = quoted.filter(|text| text.contains(' ')).collect();
    texts.join("\n\n")
}

#[test]
fn the_guide_the_page_and_the_plugin_have_no_old_words() {
    let root = root();
    let mut all = vec![root.join("README.md")];
    all.extend(files(&root.join("docs/guide"), &[".md"]));
    all.extend(files(&root.join("docs/images"), &[".svg"]));
    all.extend(files(&root.join("plugin"), &[".md", ".json"]));
    let page = root.join("crates/murmur-web/page");
    all.extend(files(&page, &[".js", ".html", ".css", ".webmanifest"]));
    assert!(all.len() > 80, "{}", all.len());
    let wrong = all.iter().flat_map(|path| {
        let mut text = fs::read_to_string(path).unwrap();
        if path.extension().is_some_and(|ending| ending == "svg") {
            let outside = |part: &str| part.split_once('>').map(|(_, text)| text.to_owned());
            text = text
                .split('<')
                .filter_map(outside)
                .collect::<Vec<_>>()
                .join(" ");
        }
        old_words(&path.to_string_lossy(), &text)
    });
    assert_none(&wrong.collect::<Vec<_>>());
}

#[test]
fn what_programs_say_has_no_old_words() {
    let mut wrong = Vec::new();
    let mut texts = 0;
    for krate in fs::read_dir(root().join("crates")).unwrap() {
        for path in files(&krate.unwrap().path().join("src"), &[".rs"]) {
            let text = sentences(&fs::read_to_string(&path).unwrap());
            texts += text.lines().count();
            wrong.extend(old_words(&path.to_string_lossy(), &text));
        }
    }
    assert!(texts > 3_000, "{texts}");
    assert_none(&wrong);
}

#[tokio::test]
async fn help_and_explanations_have_no_old_words() {
    let mut wrong = Vec::new();
    let mut lines: Vec<String> = commands();
    lines.push(String::new());
    let mut texts = 0;
    while let Some(line) = lines.pop() {
        let mut world = World::new();
        let words: Vec<_> = line.split_whitespace().chain(["--help"]).collect();
        assert_eq!(world.run(&words, daemon(status(), vec![])).await, 0);
        let help = world.out.text() + &world.err.text();
        assert!(help.contains("Usage"), "{line}: {help}");
        texts += 1;
        // The commands below this one. All of the program are there already.
        let below = help.split("\nCommands:\n").nth(1).unwrap_or_default();
        let below = below.lines().take_while(|line| line.starts_with("  "));
        let names = below.filter_map(|line| line.strip_prefix("  ")?.split(' ').next());
        lines.extend(
            names
                .filter(|name| !name.is_empty())
                .map(|name| format!("{line} {name}")),
        );
        wrong.extend(old_words(&format!("help of {line}"), &help));
    }
    assert!(texts > 80, "{texts}");
    for entry in explanations() {
        let text = format!("{} {} {}", entry.code, entry.meaning, entry.steps.join(" "));
        wrong.extend(old_words("explanation", &text));
    }
    assert_none(&wrong);
}

#[test]
fn an_old_word_is_found() {
    let found = |text: &str| old_words("a file", text).len();
    assert_eq!(found("Join a session"), 1);
    assert_eq!(found("the Orchestrator of Claude"), 1);
    assert_eq!(found("In a Claude Code session, type it"), 0);
    assert_eq!(found("Send it to a team"), 1);
    assert_eq!(found("Ask your teammates"), 0);
    assert_eq!(found("message.team"), 0);
    let far = format!("Claude{}session", " ".repeat(2 * NEAR));
    assert_eq!(found(&far), 1);
    assert_eq!(
        sentences("let a = \"one two\"; // \"b c\"\nf(\"d\")"),
        "one two\n\nb c"
    );
}
