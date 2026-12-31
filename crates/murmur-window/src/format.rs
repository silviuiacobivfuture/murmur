//! Reads the few signs of Markdown that agents write. It knows no HTML, and what it does
//! not know stays as it was written. The page reads the same in `chat/format.js`, and
//! `murmur-web/tests/formats.json` holds what both make of it.

mod inline;

use inline::spans;

/// How far the end of a bold or slanted part may be, in letters.
const REACH: usize = 1_000;
const DEEPEST: usize = 4;

/// The marks of what is open or done in a list. The page writes them as they are.
pub const OPEN: &str = "\u{2610}";
pub const DONE: &str = "\u{2611}";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Style {
    pub bold: bool,
    pub italic: bool,
    pub struck: bool,
    pub code: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    pub text: String,
    pub style: Style,
    /// The address on the web that it leads to.
    pub to: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
    Text(Vec<Span>),
    Head(usize, Vec<Span>),
    Item {
        depth: usize,
        mark: String,
        spans: Vec<Span>,
    },
    Quote(Vec<Span>),
    Code {
        lang: String,
        text: String,
    },
    /// The first row names the columns.
    Table(Vec<Vec<Vec<Span>>>),
    Rule,
}

/// Lines of one paragraph, item or quote belong together.
enum Open {
    Text,
    Head(usize),
    Item(usize, String),
    Quote,
}

pub fn read(text: &str) -> Vec<Block> {
    let lines: Vec<&str> = text.split('\n').collect();
    let mut blocks = Vec::new();
    let mut open: Option<(Open, String)> = None;
    let mut at = 0;
    while let Some(line) = lines.get(at) {
        at += 1;
        if let Some((mark, lang)) = fence(line) {
            close(&mut open, &mut blocks);
            let is_end = |one: &str| {
                let one = one.trim();
                one.starts_with(mark) && one.chars().all(|letter| mark.starts_with(letter))
            };
            let from = at;
            while lines.get(at).is_some_and(|line| !is_end(line)) {
                at += 1;
            }
            let text = lines[from..at].join("\n");
            at += 1;
            blocks.push(Block::Code {
                lang: lang.split_whitespace().next().unwrap_or_default().into(),
                text,
            });
            continue;
        }
        if line.contains('|') && lines.get(at).is_some_and(|next| is_delimiter(next)) {
            close(&mut open, &mut blocks);
            let mut rows = vec![cells(line)];
            at += 1;
            while let Some(line) = lines.get(at).filter(|line| line.contains('|')) {
                rows.push(cells(line));
                at += 1;
            }
            let width = rows[0].len();
            let whole = |row: Vec<&str>| {
                let cell = |place| row.get(place).copied().unwrap_or_default();
                (0..width).map(|place| spans(cell(place))).collect()
            };
            blocks.push(Block::Table(rows.into_iter().map(whole).collect()));
            continue;
        }
        if line.trim().is_empty() {
            close(&mut open, &mut blocks);
        } else if is_rule(line) {
            close(&mut open, &mut blocks);
            blocks.push(Block::Rule);
        } else if let Some((level, title)) = head(line) {
            close(&mut open, &mut blocks);
            open = Some((Open::Head(level), title.into()));
            close(&mut open, &mut blocks);
        } else if let Some((depth, mark, said)) = item(line) {
            close(&mut open, &mut blocks);
            open = Some((Open::Item(depth, mark), said.into()));
        } else if let Some(said) = quoted(line) {
            match &mut open {
                Some((Open::Quote, text)) => follow(text, said),
                _ => {
                    close(&mut open, &mut blocks);
                    open = Some((Open::Quote, said.into()));
                }
            }
        } else {
            match &mut open {
                Some((Open::Item(..), text)) => follow(text, line.trim()),
                Some((Open::Text, text)) => follow(text, line),
                _ => {
                    close(&mut open, &mut blocks);
                    open = Some((Open::Text, (*line).into()));
                }
            }
        }
    }
    close(&mut open, &mut blocks);
    blocks
}

/// The words alone, without any marks, for a preview.
pub fn plain(text: &str) -> String {
    let words = |spans: &[Span]| spans.iter().map(|span| span.text.as_str()).collect();
    let line = |block: &Block| match block {
        Block::Text(spans) | Block::Head(_, spans) | Block::Quote(spans) => words(spans),
        Block::Item { spans, .. } => words(spans),
        Block::Code { text, .. } => text.clone(),
        Block::Table(rows) => {
            let cells: Vec<String> = rows.iter().flatten().map(|cell| words(cell)).collect();
            cells.join(" ")
        }
        Block::Rule => String::new(),
    };
    read(text).iter().map(line).collect::<Vec<_>>().join("\n")
}

fn follow(text: &mut String, line: &str) {
    text.push('\n');
    text.push_str(line);
}

fn close(open: &mut Option<(Open, String)>, blocks: &mut Vec<Block>) {
    let Some((kind, text)) = open.take() else {
        return;
    };
    let spans = spans(&text);
    blocks.push(match kind {
        Open::Text => Block::Text(spans),
        Open::Head(level) => Block::Head(level, spans),
        Open::Item(depth, mark) => Block::Item { depth, mark, spans },
        Open::Quote => Block::Quote(spans),
    });
}

/// How many spaces a line begins with, and the rest of it. More than three are no sign.
fn indent(line: &str) -> Option<&str> {
    let rest = line.trim_start();
    let before = line[..line.len() - rest.len()].chars().count();
    (before <= 3).then_some(rest)
}

fn fence(line: &str) -> Option<(&str, &str)> {
    let rest = line.trim_start();
    let sign = rest.chars().next().filter(|sign| "`~".contains(*sign))?;
    let lang = rest.trim_start_matches(sign);
    let mark = &rest[..rest.len() - lang.len()];
    (mark.len() >= 3 && !lang.contains('`')).then(|| (mark, lang.trim()))
}

fn is_delimiter(line: &str) -> bool {
    let inner = line.trim();
    let inner = inner.strip_prefix('|').unwrap_or(inner);
    let inner = inner.strip_suffix('|').unwrap_or(inner);
    let is_cell = |cell: &str| {
        let cell = cell.trim();
        let cell = cell.strip_prefix(':').unwrap_or(cell);
        let cell = cell.strip_suffix(':').unwrap_or(cell);
        !cell.is_empty() && cell.chars().all(|sign| sign == '-')
    };
    line.contains('|') && inner.split('|').all(is_cell)
}

fn cells(line: &str) -> Vec<&str> {
    let line = line.trim();
    let line = line.strip_prefix('|').unwrap_or(line);
    let line = line.strip_suffix('|').unwrap_or(line);
    line.split('|').map(str::trim).collect()
}

fn is_rule(line: &str) -> bool {
    let Some(rest) = indent(line).map(str::trim_end) else {
        return false;
    };
    let is_of = |sign: char| rest.chars().all(|letter| letter == sign);
    rest.len() >= 3 && ['-', '*', '_'].into_iter().any(is_of)
}

fn head(line: &str) -> Option<(usize, &str)> {
    let rest = indent(line)?;
    let title = rest.trim_start_matches('#');
    let level = rest.len() - title.len();
    let is_apart = title.starts_with(char::is_whitespace);
    let title = title.trim().trim_end_matches('#').trim_end();
    let title = if title.is_empty() { "#" } else { title };
    ((1..=6).contains(&level) && is_apart && !rest.trim_start_matches('#').trim().is_empty())
        .then_some((level, title))
}

fn item(line: &str) -> Option<(usize, String, &str)> {
    let rest = line.trim_start();
    let before = &line[..line.len() - rest.len()];
    let wide: usize = before
        .chars()
        .map(|one| if one == '\t' { 4 } else { 1 })
        .sum();
    let sign = rest.split(char::is_whitespace).next()?;
    let number = sign.strip_suffix(['.', ')']).unwrap_or_default();
    let is_number =
        (1..=4).contains(&number.len()) && number.bytes().all(|digit| digit.is_ascii_digit());
    if !is_number && !["-", "*", "+", "•"].contains(&sign) {
        return None;
    }
    let after = &rest[sign.len()..];
    if after.is_empty() {
        return None;
    }
    let said = after.trim_start();
    let done = [("[ ]", OPEN), ("[x]", DONE), ("[X]", DONE)];
    let checked = done.iter().find_map(|(box_, mark)| {
        let left = said.strip_prefix(box_)?;
        let is_apart = left.starts_with(char::is_whitespace);
        is_apart.then(|| ((*mark).to_owned(), left.trim_start()))
    });
    let (mark, said) = checked.unwrap_or_else(|| {
        let mark = if is_number { sign } else { "•" };
        (mark.to_owned(), said)
    });
    Some(((wide / 2).min(4), mark, said))
}

fn quoted(line: &str) -> Option<&str> {
    let rest = indent(line)?.strip_prefix('>')?;
    Some(rest.strip_prefix(char::is_whitespace).unwrap_or(rest))
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    #[test]
    fn a_preview_has_the_words_without_marks() {
        let text =
            "# Plan\n**Begin** with `the list`.\n- [x] _one_\n\n| a | b |\n|---|---|\n| c | d |";
        assert_eq!(plain(text), "Plan\nBegin with the list.\none\na b c d");
        assert_eq!(plain("2 * 3 ** 4"), "2 * 3 ** 4");
    }

    fn told(spans: &[Span]) -> Value {
        let one = |span: &Span| {
            let mut told = json!({ "text": span.text });
            let style = span.style;
            for (name, is_on) in [
                ("b", style.bold),
                ("i", style.italic),
                ("s", style.struck),
                ("c", style.code),
            ] {
                if is_on {
                    told[name] = true.into();
                }
            }
            if let Some(to) = &span.to {
                told["to"] = to.clone().into();
            }
            told
        };
        spans.iter().map(one).collect()
    }

    fn block(block: &Block) -> Value {
        match block {
            Block::Text(spans) => json!({ "is": "text", "spans": told(spans) }),
            Block::Head(level, spans) => {
                json!({ "is": "head", "level": level, "spans": told(spans) })
            }
            Block::Item { depth, mark, spans } => {
                json!({ "is": "item", "depth": depth, "mark": mark, "spans": told(spans) })
            }
            Block::Quote(spans) => json!({ "is": "quote", "spans": told(spans) }),
            Block::Code { lang, text } => json!({ "is": "code", "lang": lang, "text": text }),
            Block::Table(rows) => {
                let rows: Vec<Vec<Value>> = rows
                    .iter()
                    .map(|row| row.iter().map(|cell| told(cell)).collect())
                    .collect();
                json!({ "is": "table", "rows": rows })
            }
            Block::Rule => json!({ "is": "rule" }),
        }
    }

    #[test]
    fn it_reads_what_the_page_reads() {
        let all = include_str!("../../murmur-web/tests/formats.json");
        let all: Vec<Value> = serde_json::from_str(all).unwrap();
        assert!(all.len() > 15);
        for one in all {
            let text = one["text"].as_str().unwrap();
            let read: Vec<Value> = read(text).iter().map(block).collect();
            assert_eq!(Value::from(read), one["blocks"], "{text}");
        }
    }
}
