//! Reads the few signs of Markdown that agents write. It knows no HTML, and what it does
//! not know stays as it was written. The page reads the same in `chat/format.js`, and
//! `murmur-web/tests/formats.json` holds what both make of it.

/// How far the end of a bold or slanted part may be, in letters.
const REACH: usize = 1_000;
const DEEPEST: usize = 4;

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
    let wide: usize = before.chars().map(|one| if one == '\t' { 4 } else { 1 }).sum();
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
    let done = [("[ ]", "☐"), ("[x]", "☑"), ("[X]", "☑")];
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

pub fn spans(text: &str) -> Vec<Span> {
    let letters: Vec<char> = text.chars().collect();
    let mut found = Vec::new();
    look_through(&letters, Style::default(), 0, &mut found);
    found
}

/// What begins at a sign, and where the text goes on after it.
enum Found {
    Plain(String),
    Span(Span),
    Inside(usize, usize, Style),
}

fn look_through(letters: &[char], style: Style, deep: usize, found: &mut Vec<Span>) {
    let mut plain = String::new();
    let mut at = 0;
    while at < letters.len() {
        let next = match letters[at] {
            '\\' => escaped(letters, at),
            '`' => Some(code(letters, at, style)),
            '[' => named_link(letters, at, style),
            'h' if at == 0 || !letters[at - 1].is_alphanumeric() => link(letters, at, style),
            '*' | '_' | '~' if deep < DEEPEST => styled(letters, at, style),
            _ => None,
        };
        let Some((end, next)) = next else {
            plain.push(letters[at]);
            at += 1;
            continue;
        };
        at = end;
        let span = match next {
            Found::Plain(text) => {
                plain.push_str(&text);
                continue;
            }
            Found::Span(span) => Some(span),
            Found::Inside(from, to, inner) => {
                flush(&mut plain, style, found);
                look_through(&letters[from..to], inner, deep + 1, found);
                None
            }
        };
        flush(&mut plain, style, found);
        found.extend(span);
    }
    flush(&mut plain, style, found);
}

fn flush(plain: &mut String, style: Style, found: &mut Vec<Span>) {
    if !plain.is_empty() {
        found.push(Span {
            text: std::mem::take(plain),
            style,
            to: None,
        });
    }
}

fn escaped(letters: &[char], at: usize) -> Option<(usize, Found)> {
    let next = letters.get(at + 1)?;
    let is_sign = "\\*_`~[]".contains(*next);
    is_sign.then(|| (at + 2, Found::Plain((*next).into())))
}

fn code(letters: &[char], at: usize, style: Style) -> (usize, Found) {
    let count = run(&letters[at..], '`');
    let last = letters.len().min(at + REACH);
    let mut end = at + count;
    while end < last {
        let signs = run(&letters[end..], '`');
        if signs == count {
            let mut inside = &letters[at + count..end];
            // A space at each side keeps signs apart, and is no part of it.
            if let [' ', middle @ .., ' '] = inside
                && middle.iter().any(|one| *one != ' ')
            {
                inside = middle;
            }
            let span = Span {
                text: inside.iter().collect(),
                style: Style {
                    code: true,
                    ..style
                },
                to: None,
            };
            return (end + count, Found::Span(span));
        }
        end += signs.max(1);
    }
    (at + count, Found::Plain("`".repeat(count)))
}

fn run(letters: &[char], sign: char) -> usize {
    letters.iter().take_while(|one| **one == sign).count()
}

/// Nothing but the web, and only names that cannot look like another one.
fn is_address(to: &str) -> bool {
    let rest = to.strip_prefix("https://").or(to.strip_prefix("http://"));
    let Some(rest) = rest else { return false };
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (host, port) = rest[..end].split_once(':').unwrap_or((&rest[..end], "0"));
    let is_host = |one: u8| one.is_ascii_alphanumeric() || b".-".contains(&one);
    let is_port = !port.is_empty() && port.bytes().all(|one| one.is_ascii_digit());
    !host.is_empty() && host.bytes().all(is_host) && is_port
}

fn is_of_address(letter: char) -> bool {
    !letter.is_whitespace() && !"<>\"".contains(letter)
}

fn named_link(letters: &[char], at: usize, style: Style) -> Option<(usize, Found)> {
    let rest = &letters[at + 1..letters.len().min(at + 2_400)];
    let name = rest.iter().position(|one| "[]\n".contains(*one))?;
    if !(1..=300).contains(&name) || rest[name] != ']' || rest.get(name + 1) != Some(&'(') {
        return None;
    }
    let to = &rest[name + 2..];
    let length = to.iter().take_while(|one| is_of_address(**one)).count();
    // The first bracket that closes it, unless another one follows at once.
    let end = (1..length).find(|end| to[*end] == ')' && to.get(end + 1) != Some(&')'))?;
    let address: String = to[..end].iter().collect();
    let span = Span {
        text: rest[..name].iter().collect(),
        style,
        to: Some(address),
    };
    let is_web = span.to.as_deref().is_some_and(is_address);
    is_web.then_some((at + name + end + 4, Found::Span(span)))
}

fn link(letters: &[char], at: usize, style: Style) -> Option<(usize, Found)> {
    let rest = &letters[at..letters.len().min(at + 2_000)];
    let fits = |one: &&char| is_of_address(**one) && **one != '`';
    let mut to: String = rest.iter().take_while(fits).collect();
    if !to.starts_with("http://") && !to.starts_with("https://") {
        return None;
    }
    // The sentence goes on after it.
    while to.ends_with(|last| ".,;:!?'*_])".contains(last)) {
        if to.ends_with(')') && to.matches('(').count() >= to.matches(')').count() {
            break;
        }
        to.pop();
    }
    let end = at + to.chars().count();
    is_address(&to).then(|| {
        let span = Span {
            text: to.clone(),
            style,
            to: Some(to),
        };
        (end, Found::Span(span))
    })
}

fn styled(letters: &[char], at: usize, style: Style) -> Option<(usize, Found)> {
    let sign = letters[at];
    let size = match letters.get(at + 1) {
        Some(next) if *next == sign => 2,
        _ if sign == '~' => return None,
        _ => 1,
    };
    let inner = match (sign, size) {
        ('~', _) => Style {
            struck: true,
            ..style
        },
        (_, 2) => Style {
            bold: true,
            ..style
        },
        _ => Style {
            italic: true,
            ..style
        },
    };
    let plain = Some((at + size, Found::Plain(sign.to_string().repeat(size))));
    let is_blank = |place: usize| letters.get(place).is_none_or(|one| one.is_whitespace());
    let is_wordy = |place: usize| letters.get(place).is_some_and(|one| one.is_alphanumeric());
    let is_sign = |place: usize| letters.get(place) == Some(&sign);
    if is_blank(at + size) || (sign == '_' && at > 0 && is_wordy(at - 1)) {
        return plain;
    }
    for end in at + size + 1..letters.len().min(at + REACH) {
        let is_mark = is_sign(end) && (size == 1 || is_sign(end + 1));
        if !is_mark || is_blank(end - 1) {
            continue;
        }
        // Of three signs the last two close it.
        let goes_on = is_sign(end + size) || (size == 1 && is_sign(end - 1));
        if goes_on || (sign == '_' && is_wordy(end + size)) {
            continue;
        }
        return Some((end + size, Found::Inside(at + size, end, inner)));
    }
    plain
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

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
