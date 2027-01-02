//! What tools do, in plain words.

use std::collections::HashSet;

use super::track::{Step, Track};
use crate::{
    icons,
    text::{one_line, plural},
};

/// What the use of a tool is.
pub struct Deed {
    /// What it is counted as. Empty for tools that are not known.
    pub group: &'static str,
    done: String,
    /// The field that says what it was done to, and what to say without it.
    field: &'static str,
    otherwise: &'static str,
}

const KNOWN: [(&str, [&str; 4]); 18] = [
    ("Read", ["read", "Read", "file_path", "a file"]),
    ("Write", ["change", "Wrote", "file_path", "a file"]),
    ("Edit", ["change", "Changed", "file_path", "a file"]),
    ("MultiEdit", ["change", "Changed", "file_path", "a file"]),
    (
        "NotebookEdit",
        ["change", "Changed", "notebook_path", "a notebook"],
    ),
    ("Bash", ["run", "Ran", "command", "a command"]),
    ("PowerShell", ["run", "Ran", "command", "a command"]),
    ("Grep", ["search", "Searched for", "pattern", "text"]),
    ("Glob", ["search", "Searched for files", "pattern", ""]),
    ("WebFetch", ["open", "Opened", "url", "a web page"]),
    (
        "WebSearch",
        ["web", "Searched the web for", "query", "something"],
    ),
    ("TodoWrite", ["plan", "Updated its list of tasks", "", ""]),
    ("TaskCreate", ["plan", "Added a task:", "subject", ""]),
    ("TaskUpdate", ["plan", "Updated a task", "", ""]),
    ("Skill", ["skill", "Used the skill", "skill", ""]),
    ("AskUserQuestion", ["ask", "Asked you a question", "", ""]),
    ("Task", ["agent", "Subagent", "description", ""]),
    ("Agent", ["agent", "Subagent", "description", ""]),
];

pub fn deed_of(tool: &str) -> Deed {
    let is_murmur = |end: &str| {
        let before = tool.strip_suffix(end);
        before.is_some_and(|before| before.contains("murmur"))
    };
    let known = KNOWN.iter().find(|(name, _)| *name == tool);
    let [group, done, field, otherwise] = match known {
        Some((_, deed)) => *deed,
        None if is_murmur("__send") => ["message", "Sent a message to", "to", "an agent"],
        None if is_murmur("__ask_human") => ["ask", "Asked you a question", "", ""],
        None => {
            return Deed {
                group: "",
                done: format!("Used {}", tool_name(tool)),
                field: "",
                otherwise: "",
            };
        }
    };
    Deed {
        group,
        done: done.into(),
        field,
        otherwise,
    }
}

fn counted(group: &str, count: u64) -> String {
    match group {
        "read" => format!("read {}", plural(count, "file", "files")),
        "change" => format!("changed {}", plural(count, "file", "files")),
        "run" => format!("ran {}", plural(count, "command", "commands")),
        "search" => format!("searched {}", plural(count, "time", "times")),
        "open" => format!("opened {}", plural(count, "web page", "web pages")),
        "web" => format!("searched the web {}", plural(count, "time", "times")),
        "plan" => "updated its list of tasks".into(),
        "skill" => format!("used {}", plural(count, "skill", "skills")),
        "ask" => format!("asked you {}", plural(count, "question", "questions")),
        _ => format!("sent {}", plural(count, "message", "messages")),
    }
}

/// Tools of a server are named `mcp__server__tool`.
pub fn tool_name(name: &str) -> String {
    let parts = name.strip_prefix("mcp__").and_then(|rest| {
        let (server, tool) = rest.split_once("__")?;
        (!server.is_empty() && !tool.is_empty()).then_some((server, tool))
    });
    if let Some((server, tool)) = parts {
        return format!("{} of {}", one_line(tool, 60), one_line(server, 60));
    }
    match one_line(name, 60) {
        name if name.is_empty() => "a tool".into(),
        name => name,
    }
}

/// The text of a tool has a line for each field, and longer ones begin on the
/// next line.
pub fn field_of<'a>(text: &'a str, name: &str) -> &'a str {
    let mut lines = text.lines();
    while let Some(line) = lines.next() {
        let value = line.strip_prefix(name).and_then(|l| l.strip_prefix(':'));
        if let Some(value) = value.map(str::trim) {
            return match value {
                "" => lines.next().unwrap_or_default().trim(),
                value => value,
            };
        }
    }
    ""
}

/// Such as "Read 4 files, ran 2 commands".
pub fn summary<'a>(track: &Track, steps: impl IntoIterator<Item = &'a Step>) -> String {
    let steps: Vec<_> = steps.into_iter().collect();
    let mut counts: Vec<(&str, HashSet<&str>)> = Vec::new();
    let mut others = Vec::new();
    for step in &steps {
        let Some(tool) = step.tool.map(|place| &track.pieces[place]) else {
            continue;
        };
        let deed = deed_of(&tool.entry.name);
        if deed.group.is_empty() {
            others.push(tool_name(&tool.entry.name));
            continue;
        }
        // The same file twice is one file.
        let about = match deed.group {
            "read" | "change" => field_of(&tool.entry.text, deed.field),
            _ => "",
        };
        let about = if about.is_empty() { &step.key } else { about };
        match counts.iter_mut().find(|(group, _)| *group == deed.group) {
            Some((_, all)) => {
                all.insert(about);
            }
            None => counts.push((deed.group, HashSet::from([about]))),
        }
    }
    let mut parts: Vec<_> = counts
        .iter()
        .map(|(group, all)| counted(group, all.len() as u64))
        .collect();
    if let Some(first) = others.first() {
        let count = others.len();
        parts.push(match others.iter().all(|other| other == first) {
            true if count == 1 => format!("used {first}"),
            true => format!("used {first} {count} times"),
            false => format!("used {count} other tools"),
        });
    }
    let thoughts = steps.iter().filter(|step| step.thought.is_some()).count();
    if parts.is_empty() && thoughts > 0 {
        parts.push(format!(
            "thought {}",
            plural(thoughts as u64, "time", "times")
        ));
    }
    if parts.is_empty() {
        return plural(steps.len() as u64, "earlier result", "earlier results");
    }
    let text = parts.join(", ");
    let mut letters = text.chars();
    let first = letters.next().map(|first| first.to_ascii_uppercase());
    first.into_iter().chain(letters).collect()
}

pub fn title(track: &Track, step: &Step) -> String {
    if step.thought.is_some() {
        return "Thinking".into();
    }
    let Some(tool) = step.tool.map(|place| &track.pieces[place].entry) else {
        return "Result of an earlier step".into();
    };
    let deed = deed_of(&tool.name);
    let mut about = String::new();
    // Its start could be the secret.
    if !deed.field.is_empty() && !tool.sensitive {
        let field = field_of(&tool.text, deed.field);
        // The end of a path says the most. All of it is in the input.
        let shown = match deed.field.ends_with("_path") {
            true => field.rmatch_indices('/').nth(1),
            false => None,
        };
        about = one_line(shown.map_or(field, |(at, _)| &field[at + 1..]), 160);
    }
    let about = if about.is_empty() {
        deed.otherwise
    } else {
        &about
    };
    let words = format!("{} {about}", deed.done).trim_end().to_owned();
    match step
        .tool
        .and_then(|place| track.pieces[place].change.as_ref())
    {
        // How long it is could not help to guess the secret, but nothing of it is said.
        Some(_) if tool.sensitive => words,
        Some(change) if change.is_whole => {
            let lines = plural(change.added as u64, "line", "lines");
            format!("{words}, {lines}")
        }
        Some(change) => format!("{words}, +{} −{}", change.added, change.removed),
        None => words,
    }
}

/// What kind of step it is, seen without reading.
pub fn glyph(track: &Track, step: &Step) -> &'static str {
    if step.thought.is_some() {
        return icons::CHAT_TEXT;
    }
    let tool = step
        .tool
        .map(|place| track.pieces[place].entry.name.as_str());
    match deed_of(tool.unwrap_or_default()).group {
        "read" => icons::FILE,
        "change" => icons::PENCIL_SIMPLE,
        "run" => icons::TERMINAL_WINDOW,
        "search" => icons::MAGNIFYING_GLASS,
        "open" | "web" => icons::GLOBE,
        "message" => icons::PAPER_PLANE_RIGHT,
        "ask" => icons::HAND_PALM,
        "plan" => icons::CHECK_SQUARE,
        "agent" => icons::TREE_STRUCTURE,
        _ => icons::WRENCH,
    }
}

/// Steps with the same one that follow each other can be one line. `None` for what has to
/// be seen on its own: what failed, and what is not over.
pub fn alike(track: &Track, step: &Step) -> Option<String> {
    let tool = &track.pieces[step.tool?].entry.name;
    if step.is_unanswered() || track.has_failed(step) {
        return None;
    }
    Some(match deed_of(tool).group {
        "" => tool.clone(),
        group => group.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tools_are_named_in_plain_words() {
        assert_eq!(tool_name("mcp__browser__take_shot"), "take_shot of browser");
        assert_eq!(tool_name("mcp____x"), "mcp____x");
        assert_eq!(tool_name("\u{202e}"), "a tool");
        let deed = deed_of("mcp__plugin_murmur_murmur__send");
        assert_eq!((deed.group, deed.field), ("message", "to"));
        assert_eq!(deed_of("send").group, "");
    }

    #[test]
    fn a_field_is_found_at_its_line_or_below_it() {
        let text = "description: Look\nprompt:\n  All of it\npath_x: 1\npath: /a/b";
        assert_eq!(field_of(text, "description"), "Look");
        assert_eq!(field_of(text, "prompt"), "All of it");
        assert_eq!(field_of(text, "path"), "/a/b");
        assert_eq!(field_of(text, "missing"), "");
        assert_eq!(field_of("prompt:", "prompt"), "");
    }
}
