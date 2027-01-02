//! What the use of a tool changed in a file, line by line, and the fields of its input.

use murmur_proto::WorkEntry;

use crate::kit::{Line, compare, folded};

/// Longer parts are not compared line by line. All of the old ones go, and all new ones come.
const MOST: usize = 300;

const EDIT: [&str; 4] = ["file_path", "new_string", "old_string", "replace_all"];
const WRITE: [&str; 2] = ["content", "file_path"];
const SEND: [&str; 6] = ["files", "next", "reply_to", "text", "to", "why"];

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Change {
    pub lines: Vec<Line>,
    pub added: usize,
    pub removed: usize,
    /// The whole file was written, so nobody knows what was there before.
    pub is_whole: bool,
}

/// Where each field begins and what it holds. `None` if a value looks like a field itself,
/// since nobody can tell then where it ends.
fn fields<'a>(text: &'a str, names: &[&'static str]) -> Option<Vec<(&'static str, &'a str)>> {
    let mut found: Vec<(&'static str, usize, usize)> = Vec::new();
    let mut at = 0;
    for line in text.split('\n') {
        let name = names.iter().find(|name| {
            let rest = line.strip_prefix(**name).and_then(|l| l.strip_prefix(':'));
            rest.is_some_and(|rest| rest.is_empty() || rest.starts_with(' '))
        });
        if let Some(name) = name {
            if found.iter().any(|(known, ..)| known == name) {
                return None;
            }
            // Longer values begin on the next line.
            let is_below = line.len() == name.len() + 1;
            found.push((name, at, (at + name.len() + 2).min(text.len())));
            if is_below && at + line.len() >= text.len() {
                found.pop();
            }
        }
        at += line.len() + 1;
    }
    let ends = found.iter().skip(1).map(|(_, at, _)| at - 1);
    let ends: Vec<_> = ends.chain([text.len()]).collect();
    let fields = found.iter().zip(ends);
    let fields = fields.map(|((name, _, from), end)| (*name, text.get(*from..end).unwrap_or("")));
    Some(fields.collect())
}

/// The words that an agent sent to another one.
pub fn sent(text: &str) -> Option<&str> {
    let fields = fields(text, &SEND)?;
    let found = fields.into_iter().find(|(name, _)| *name == "text");
    found.map(|(_, words)| words.trim())
}

/// What an edit changed. `None` for other tools, and if only a part of the input is known.
pub fn of(entry: &WorkEntry) -> Option<Change> {
    if entry.is_cut {
        return None;
    }
    let value = |names: &[&'static str], wanted: &str| {
        let fields = fields(&entry.text, names)?;
        let found = fields.into_iter().find(|(name, _)| *name == wanted);
        found.map(|(_, value)| value)
    };
    match entry.name.as_str() {
        "Edit" => {
            let new = value(&EDIT, "new_string").unwrap_or("");
            let old = value(&EDIT, "old_string").unwrap_or("");
            (new != old).then(|| between(old, new))
        }
        "Write" => Some(Change {
            is_whole: true,
            ..between("", value(&WRITE, "content")?)
        }),
        _ => None,
    }
}

fn between(old: &str, new: &str) -> Change {
    let lines = match old.lines().count().max(new.lines().count()) <= MOST {
        true => folded(&compare(old, new)),
        false => {
            let gone = old.lines().map(|line| Line::Gone(line.into()));
            let came = new.lines().map(|line| Line::New(line.into()));
            gone.chain(came).collect()
        }
    };
    let count = |is: fn(&Line) -> bool| lines.iter().filter(|line| is(line)).count();
    Change {
        added: count(|line| matches!(line, Line::New(_))),
        removed: count(|line| matches!(line, Line::Gone(_))),
        lines,
        is_whole: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_counts_what_came_and_went() {
        let change = between("a\nb\nc\nd", "a\nx\nc\ny\nd");
        assert_eq!((change.added, change.removed), (2, 1));
        let long = "line\n".repeat(MOST + 1);
        let change = between(&long, "one");
        assert_eq!((change.added, change.removed), (1, MOST + 1));
    }

    #[test]
    fn a_field_ends_where_the_next_one_begins() {
        let text = "file_path: a.rs\nnew_string:\nfn a() {\n}\nold_string: fn a() {}";
        let found = fields(text, &EDIT).unwrap();
        assert_eq!(found[1], ("new_string", "fn a() {\n}"));
        assert_eq!(found[2], ("old_string", "fn a() {}"));
        // A value that looks like a field could end anywhere.
        let hostile = "new_string:\nx\nold_string: y\nold_string: z";
        assert_eq!(fields(hostile, &EDIT), None);
        assert_eq!(
            sent("text:\nHi\nthere\nto: web@laptop\nwhy: x"),
            Some("Hi\nthere")
        );
        assert_eq!(sent("text: Hi\nto: web@laptop"), Some("Hi"));
    }
}
