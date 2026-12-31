//! What is inside one line: bold, italic, code and links.

use super::{DEEPEST, REACH, Span, Style};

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
