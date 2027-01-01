//! The colours of code: notes, texts, numbers and the words of the language. It knows only
//! a little of each language, and what it does not know stays plain. `colours.js` of the
//! page has the same rules.

use std::ops::Range;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ink {
    Note,
    Text,
    Number,
    Word,
    Added,
    Removed,
}

pub type Colour = (Range<usize>, Ink);

const WORDS: &str = "abstract|alias|and|any|as|assert|async|await|begin|bool|boolean|break|byte|case|catch|char|class|const|constexpr|continue|crate|data|def|default|defer|\
del|delete|do|done|double|dyn|elif|else|elsif|end|enum|esac|except|export|extends|extern|false|fi|final|finally|float|fn|for|foreach|from|func|function|global|go|goto|\
if|impl|implements|import|in|include|inherit|init|inline|instanceof|int|interface|internal|is|lambda|let|local|long|loop|match|mod|module|move|mut|mutable|namespace|new|nil|none|None|not|null|\
nullptr|object|of|operator|or|override|package|pass|private|protected|protocol|pub|public|raise|range|readonly|record|ref|rescue|return|sealed|self|Self|short|signed|sizeof|static|struct|super|\
suspend|switch|synchronized|template|then|this|throw|throws|trait|true|True|False|try|type|typedef|typename|typeof|undefined|union|unless|unsafe|unsigned|until|use|using|val|var|virtual|void|volatile|when|where|while|with|yield";
const SQL: &str = "add|all|alter|and|as|asc|begin|between|by|case|check|column|commit|constraint|create|default|delete|desc|distinct|drop|else|end|exists|foreign|from|full|group|having|if|in|index|inner|insert|into|\
is|join|key|left|like|limit|not|null|offset|on|or|order|outer|primary|references|returning|right|rollback|select|set|table|then|transaction|union|unique|update|values|view|when|where|with";

/// What a language has. A mark that it does not have means something else there.
#[derive(Clone, Copy, Default)]
struct Language {
    slashes: bool,
    hash: bool,
    dashes: bool,
    /// Lua has long notes of its own.
    lua: bool,
    /// Notes only at the start of a line.
    ini: bool,
    rem: bool,
    triple: bool,
    double: bool,
    single: bool,
    /// Only a single sign between two of these marks.
    letter: bool,
    long: bool,
    sql: bool,
}

const NONE: Language = Language {
    slashes: false,
    hash: false,
    dashes: false,
    lua: false,
    ini: false,
    rem: false,
    triple: false,
    double: true,
    single: false,
    letter: false,
    long: false,
    sql: false,
};
const C: Language = Language {
    slashes: true,
    letter: true,
    ..NONE
};
const SCRIPT: Language = Language {
    slashes: true,
    single: true,
    long: true,
    ..NONE
};
const SHELL: Language = Language {
    hash: true,
    single: true,
    ..NONE
};

fn known(language: &str) -> Language {
    match language {
        "rust" | "c" | "cpp" | "java" | "csharp" | "kotlin" | "swift" | "scala" => C,
        "dart" | "javascript" | "typescript" | "css" => SCRIPT,
        "go" => Language { long: true, ..C },
        "php" => Language {
            slashes: true,
            ..SHELL
        },
        "hcl" => Language {
            slashes: true,
            hash: true,
            ..NONE
        },
        "python" | "toml" => Language {
            triple: true,
            ..SHELL
        },
        "ini" => Language { ini: true, ..NONE },
        "batch" => Language { rem: true, ..NONE },
        "sql" => Language {
            dashes: true,
            single: true,
            sql: true,
            ..NONE
        },
        "lua" => Language {
            lua: true,
            single: true,
            ..NONE
        },
        "json" => NONE,
        _ => SHELL,
    }
}

/// The parts with a colour, in their order.
pub fn colours_of(text: &str, language: &str) -> Vec<Colour> {
    match language {
        "diff" => of_lines(text),
        "html" | "xml" => of_marks(text),
        _ => of_code(text, known(language)),
    }
}

fn is_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

/// The end of the line that `at` is in.
fn line_end(text: &str, at: usize) -> usize {
    text[at..].find('\n').map_or(text.len(), |end| at + end)
}

/// After the next `end`, or the end of the text.
fn after(text: &str, at: usize, end: &str) -> usize {
    text.get(at..)
        .and_then(|rest| rest.find(end))
        .map_or(text.len(), |found| at + found + end.len())
}

fn of_code(text: &str, language: Language) -> Vec<Colour> {
    let words: Vec<&str> = match language.sql {
        true => SQL.split('|').collect(),
        false => WORDS.split('|').collect(),
    };
    let words: std::collections::HashSet<&str> = words.into_iter().collect();
    let bytes = text.as_bytes();
    let mut found = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let end = note(text, at, language).map(|end| (end, Ink::Note));
        let end = end.or_else(|| quoted(text, at, language).map(|end| (end, Ink::Text)));
        let end = end.or_else(|| number(bytes, at).map(|end| (end, Ink::Number)));
        if let Some((end, ink)) = end {
            found.push((at..end, ink));
            at = end.max(at + 1);
            continue;
        }
        if bytes[at].is_ascii_alphabetic() || matches!(bytes[at], b'_' | b'$') {
            let rest = bytes[at..].iter();
            let length = rest
                .take_while(|byte| is_word(**byte) || **byte == b'$')
                .count();
            let word = &text[at..at + length];
            let is_known = match language.sql {
                true => words.contains(word.to_ascii_lowercase().as_str()),
                false => words.contains(word),
            };
            if is_known {
                found.push((at..at + length, Ink::Word));
            }
            at += length;
            continue;
        }
        at += 1;
        while !text.is_char_boundary(at) {
            at += 1;
        }
    }
    found
}

fn note(text: &str, at: usize, language: Language) -> Option<usize> {
    let rest = &text.as_bytes()[at..];
    let before = text.as_bytes()[..at].last().copied();
    let is_first = before.is_none_or(|byte| byte == b'\n');
    if language.slashes || language.sql {
        if rest.starts_with(b"/*") {
            return Some(after(text, at + 2, "*/"));
        }
        if language.slashes && rest.starts_with(b"//") {
            return Some(line_end(text, at));
        }
    }
    if language.lua && rest.starts_with(b"--[[") {
        return Some(after(text, at + 4, "]]"));
    }
    if (language.dashes || language.lua) && rest.starts_with(b"--") {
        return Some(line_end(text, at));
    }
    let is_free = before.is_none_or(|byte| !is_word(byte) && !b"$&{".contains(&byte));
    if language.hash && rest[0] == b'#' && is_free {
        return Some(line_end(text, at));
    }
    if (language.ini || language.rem) && is_first {
        let end = line_end(text, at);
        let line = text[at..end].trim_start_matches([' ', '\t']);
        let is_rem = || {
            let word = line
                .get(..3)
                .is_some_and(|word| word.eq_ignore_ascii_case("rem"));
            line.starts_with("::")
                || word && !line.as_bytes().get(3).is_some_and(|byte| is_word(*byte))
        };
        if (language.ini && line.starts_with(['#', ';'])) || (language.rem && is_rem()) {
            return Some(end);
        }
    }
    None
}

fn quoted(text: &str, at: usize, language: Language) -> Option<usize> {
    let rest = &text[at..];
    if language.triple {
        for mark in [r#"""""#, "'''"] {
            if rest.starts_with(mark) {
                return Some(after(text, at + 3, mark));
            }
        }
    }
    let mark = rest.as_bytes()[0];
    match mark {
        b'"' if language.double => Some(closed(text, at, mark, false)),
        b'\'' if language.single => Some(closed(text, at, mark, false)),
        b'`' if language.long => Some(closed(text, at, mark, true)),
        b'\'' if language.letter => letter(text, at),
        _ => None,
    }
}

/// After the mark that ends a text, or where its line does.
fn closed(text: &str, at: usize, mark: u8, has_lines: bool) -> usize {
    let bytes = text.as_bytes();
    let mut now = at + 1;
    while now < bytes.len() {
        match bytes[now] {
            b'\\'
                if bytes
                    .get(now + 1)
                    .is_some_and(|next| *next != b'\n' || has_lines) =>
            {
                now += 2
            }
            b'\n' if !has_lines => return now,
            byte if byte == mark => return now + 1,
            _ => now += 1,
        }
    }
    let mut end = now.min(bytes.len());
    while !text.is_char_boundary(end) {
        end += 1;
    }
    end
}

fn letter(text: &str, at: usize) -> Option<usize> {
    let mut signs = text[at + 1..].char_indices();
    let (_, first) = signs.next()?;
    let end = match first {
        '\\' => {
            let (_, second) = signs
                .next()
                .filter(|(_, sign)| !"\n'".contains(*sign) || *sign == '\'')?;
            let rest = at + 2 + second.len_utf8();
            let more = text[rest..].chars().take(10);
            let more: usize = more
                .take_while(|sign| !"\n'".contains(*sign))
                .map(char::len_utf8)
                .sum();
            rest + more
        }
        '\n' | '\'' => return None,
        sign => at + 1 + sign.len_utf8(),
    };
    text[end..].starts_with('\'').then_some(end + 1)
}

fn number(bytes: &[u8], at: usize) -> Option<usize> {
    let before = bytes[..at].last();
    if !bytes[at].is_ascii_digit() || before.is_some_and(|byte| is_word(*byte) || *byte == b'.') {
        return None;
    }
    let digits = |mut at: usize| {
        while bytes.get(at).is_some_and(|byte| is_word(*byte)) {
            at += 1;
        }
        at
    };
    let mut end = digits(at);
    let is_digit = |at: usize| bytes.get(at).is_some_and(u8::is_ascii_digit);
    if bytes.get(end) == Some(&b'.') && is_digit(end + 1) {
        end = digits(end + 1);
    }
    // `1e-5`
    let is_power =
        matches!(bytes[end - 1], b'e' | b'E') && matches!(bytes.get(end), Some(b'+' | b'-'));
    if is_power && is_digit(end + 1) && !bytes[at..].starts_with(b"0x") {
        end = digits(end + 1);
    }
    Some(end)
}

fn of_lines(text: &str) -> Vec<Colour> {
    let mut found = Vec::new();
    let mut at = 0;
    for line in text.split('\n') {
        let is_head = ["+++", "---", "@@", "diff ", "index "];
        let ink = match line.as_bytes().first() {
            _ if is_head.iter().any(|head| line.starts_with(head)) => Some(Ink::Word),
            Some(b'+') => Some(Ink::Added),
            Some(b'-') => Some(Ink::Removed),
            _ => None,
        };
        found.extend(ink.map(|ink| (at..at + line.len(), ink)));
        at += line.len() + 1;
    }
    found
}

fn of_marks(text: &str) -> Vec<Colour> {
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(next) = text[at..].find('<') {
        at += next;
        if text[at..].starts_with("<!--") {
            let end = after(text, at + 4, "-->");
            found.push((at..end, Ink::Note));
            at = end;
            continue;
        }
        let inside = at + 1 + usize::from(text[at + 1..].starts_with('/'));
        if !text[inside..].starts_with(|sign: char| sign.is_ascii_alphabetic()) {
            at += 1;
            continue;
        }
        let end = text[inside..].find(['<', '>']);
        let end = end.map_or(text.len(), |end| inside + end);
        let is_name = |sign: char| sign.is_ascii_alphanumeric() || "_:.-".contains(sign);
        let name = text[inside..end].find(|sign| !is_name(sign));
        let name = name.map_or(end, |name| inside + name);
        found.push((at..name, Ink::Word));
        let mut rest = name;
        while let Some(from) = text[rest..end].find(['"', '\'']) {
            let from = rest + from;
            let mark = &text[from..=from];
            let Some(until) = text[from + 1..end].find(mark) else {
                break;
            };
            rest = from + until + 2;
            found.push((from..rest, Ink::Text));
        }
        at = end;
    }
    found
}

#[cfg(test)]
mod tests;
