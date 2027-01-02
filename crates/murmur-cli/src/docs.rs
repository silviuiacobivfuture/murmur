//! `murmur docs`: the guide in `docs/guide`, inside the program. It works without
//! the daemon and without a network.

use crate::{
    CliError, Env,
    error::exit,
    look::{Look, Tone},
    text::{indent, wrap},
};

const ONLINE: &str = "https://github.com/silviuiacobivfuture/murmur/tree/main/docs/guide";
/// Longer lines are hard to read.
const WIDTH: usize = 80;

#[derive(Debug, Clone, Copy, serde::Serialize)]
pub struct Page {
    pub topic: &'static str,
    pub about: &'static str,
    /// Markdown.
    pub text: &'static str,
}

macro_rules! page {
    ($topic:literal, $about:literal) => {
        Page {
            topic: $topic,
            about: $about,
            text: include_str!(concat!("../../../docs/guide/", $topic, ".md")),
        }
    };
}

/// Other words with one page.
const ALSO: [(&str, &str); 5] = [
    ("room", "rooms"),
    ("lead", "work"),
    ("password", "login"),
    ("restore", "backup"),
    // Before 0.9.
    ("main", "web"),
];

/// In the order to read them.
pub const PAGES: &[Page] = &[
    page!(
        "start",
        "Install murmur, connect two machines, add an agent"
    ),
    page!(
        "flows",
        "Everything you can do with murmur, as short stories"
    ),
    page!("example", "One task with two agents, from start to end"),
    page!(
        "agents",
        "Let Claude sessions take part, name and restart them"
    ),
    page!(
        "messages",
        "Send messages and files, and see what became of them"
    ),
    page!("approvals", "Decide what agents may do, and answer them"),
    page!("work", "Who leads, who does what, and what a room is for"),
    page!(
        "context",
        "Tell your agents how to work, with help from Claude"
    ),
    page!(
        "plane",
        "Connect Plane, who did what there, and where its key is"
    ),
    page!("tasks", "What your agents have to do, and your part in it"),
    page!("clipboard", "Copy on one machine and paste on another"),
    page!("nets", "Several networks, and which one the room is on"),
    page!("rooms", "Several rooms, and working with other people"),
    page!("screens", "The window, the page, your phone, notifications"),
    page!(
        "sounds",
        "Which machine plays sounds, for what, and when not"
    ),
    page!("web", "Which machine serves the page, and who is signed in"),
    page!("afar", "See and set one machine from another one"),
    page!("ssh", "Open your other machines, and commands for agents"),
    page!(
        "login",
        "Your password, when murmur asks for it, a forgotten one"
    ),
    page!("security", "What is protected, the PIN, a lost machine"),
    page!(
        "backup",
        "Make a backup, bring it back, and a machine that is lost"
    ),
    page!("upkeep", "Updates, storage, and how to remove murmur"),
    page!("trouble", "What to do when something does not work"),
];

pub fn run(env: &mut Env, topic: Option<&str>) -> Result<u8, CliError> {
    let look = env.look();
    let Some(typed) = topic else {
        if env.json {
            env.print_json(&PAGES)?;
        } else {
            env.print(&list(&look, "Guide", PAGES))?;
        }
        return Ok(exit::OK);
    };
    let word = typed.trim().to_lowercase();
    let is_also = |(other, _): &&(&str, &str)| *other == word;
    let word = ALSO
        .iter()
        .find(is_also)
        .map_or(word.as_str(), |(_, page)| page);
    if let Some(page) = PAGES.iter().find(|page| page.topic == word) {
        if env.json {
            env.print_json(page)?;
        } else {
            env.print(&render(&look, page.text))?;
        }
        return Ok(exit::OK);
    }
    // A word such as `pin` leads to the pages about it.
    let about = |page: &&Page| !word.is_empty() && page.text.to_lowercase().contains(word);
    let found: Vec<Page> = PAGES.iter().filter(about).copied().collect();
    if found.is_empty() {
        return Err(CliError::UnknownTopic(typed.into()));
    }
    if env.json {
        env.print_json(&found)?;
    } else {
        env.print(&list(
            &look,
            &format!("Pages that mention {word:?}"),
            &found,
        ))?;
    }
    Ok(exit::OK)
}

fn list(look: &Look, title: &str, pages: &[Page]) -> String {
    let rows: Vec<_> = pages.iter().map(|page| (page.topic, page.about)).collect();
    let hint = format!("Read one with `murmur docs <topic>`. With pictures: {ONLINE}");
    format!(
        "{}{}\n{}",
        look.heading(title),
        look.choices(&rows),
        look.hint(&hint)
    )
}

/// Knows the Markdown that the guide uses: headings, paragraphs, lists and code.
fn render(look: &Look, text: &str) -> String {
    let width = Some(look.width.map_or(WIDTH, |width| width.min(WIDTH)));
    let mut out = String::new();
    let mut open = String::new();
    let mut in_code = false;
    for line in text.lines() {
        if line.starts_with("```") {
            finish(look, &mut out, &mut open, width);
            in_code = !in_code;
        } else if in_code {
            // Never broken, so that it can be copied.
            out += &format!("  {}\n", look.paint(Tone::Code, line));
        } else if line.is_empty() {
            finish(look, &mut out, &mut open, width);
            out.push('\n');
        } else if line.starts_with('#') {
            out += &look.heading(line.trim_start_matches(['#', ' ']));
        } else {
            if is_item(line) {
                finish(look, &mut out, &mut open, width);
            }
            open += if open.is_empty() { "" } else { " " };
            open += line.trim();
        }
    }
    finish(look, &mut out, &mut open, width);
    out
}

/// Writes the paragraph or list item that was collected.
fn finish(look: &Look, out: &mut String, open: &mut String, width: Option<usize>) {
    let text = std::mem::take(open);
    if text.is_empty() {
        return;
    }
    let lines = match text.split_once(' ') {
        Some((mark, rest)) if is_item(&text) => {
            let by = mark.len() + 3;
            let body = indent(rest, by, width);
            format!("  {mark} {}", body.trim_start())
        }
        _ => wrap(&text, width).join("\n"),
    };
    for line in lines.lines() {
        *out += &format!("{}\n", look.commands(Tone::Plain, line));
    }
}

/// Such as `- text` or `1. text`.
fn is_item(line: &str) -> bool {
    let mark = line.split_once(' ').map_or("", |(mark, _)| mark);
    let number = mark.strip_suffix('.').unwrap_or("");
    mark == "-" || (!number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit()))
}
