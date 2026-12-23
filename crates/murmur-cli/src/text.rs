//! Safe handling and fitting of text. Most of it comes from other machines.

use unicode_width::UnicodeWidthChar;

/// Characters that could move the cursor, reorder a line or hide content.
pub fn is_unsafe(c: char) -> bool {
    c.is_control()
        || matches!(c,
            '\u{61c}' | '\u{200b}' | '\u{200e}' | '\u{200f}' | '\u{feff}'
            | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}'
            | '\u{e0000}'..='\u{e007f}')
}

/// One safe line.
pub fn clean(text: &str) -> String {
    text.chars()
        .filter_map(|c| match c {
            '\n' | '\t' => Some(' '),
            c if is_unsafe(c) => None,
            c => Some(c),
        })
        .collect()
}

/// Safe text that keeps its line breaks.
pub fn clean_lines(text: &str) -> String {
    let lines: Vec<_> = text
        .lines()
        .map(|line| clean(&line.replace('\t', "    ")))
        .collect();
    lines.join("\n")
}

pub fn width(text: &str) -> usize {
    text.chars().map(|c| c.width().unwrap_or(0)).sum()
}

/// Shortens text to `limit` columns and marks the cut.
pub fn fit(text: &str, limit: usize) -> String {
    if width(text) <= limit {
        return text.to_owned();
    }
    let mut used = 0;
    let mut result = String::new();
    for c in text.chars() {
        used += c.width().unwrap_or(0);
        if used + 1 > limit {
            break;
        }
        result.push(c);
    }
    if limit > 0 {
        result.push('…');
    }
    result
}

/// Breaks text at spaces, and inside words longer than a line.
pub fn wrap(text: &str, limit: Option<usize>) -> Vec<String> {
    let Some(limit) = limit else {
        return text.split('\n').map(str::to_owned).collect();
    };
    let limit = limit.max(8);
    let mut lines = Vec::new();
    for line in text.split('\n') {
        // Lines that fit keep their spacing, which matters for code.
        if width(line) <= limit {
            lines.push(line.to_owned());
            continue;
        }
        let mut current = String::new();
        for word in line.split(' ') {
            if !current.is_empty() && width(&current) + 1 + width(word) > limit {
                lines.push(std::mem::take(&mut current));
            } else if !current.is_empty() {
                current.push(' ');
            }
            for c in word.chars() {
                if width(&current) + c.width().unwrap_or(0) > limit {
                    lines.push(std::mem::take(&mut current));
                }
                current.push(c);
            }
        }
        lines.push(current);
    }
    lines
}

/// Breaks long lines at spaces only, so that commands and addresses stay whole.
/// Colour codes take no room.
pub fn reflow(text: &str, limit: Option<usize>) -> String {
    let Some(limit) = limit else {
        return text.to_owned();
    };
    let lines = text.split('\n').map(|line| {
        if visible_width(line) <= limit {
            return line.to_owned();
        }
        let start = line.len() - line.trim_start().len();
        let (pad, words) = line.split_at(start);
        let mut result = pad.to_owned();
        let mut used = width(pad);
        for (index, word) in words.split(' ').enumerate() {
            let size = visible_width(word);
            if index > 0 && used + 1 + size > limit {
                result += &format!("\n{pad}");
                used = width(pad);
            } else if index > 0 {
                result.push(' ');
                used += 1;
            }
            result += word;
            used += size;
        }
        result
    });
    lines.collect::<Vec<_>>().join("\n")
}

fn visible_width(text: &str) -> usize {
    // Only our own colour codes remain in text that is ready to print.
    let mut pieces = text.split("\x1b[");
    let first = pieces.next().map_or(0, width);
    let rest = pieces.map(|piece| width(piece.split_once('m').map_or("", |(_, text)| text)));
    first + rest.sum::<usize>()
}

/// Indents wrapped text. `limit` is the full width, including the indent.
pub fn indent(text: &str, by: usize, limit: Option<usize>) -> String {
    let pad = " ".repeat(by);
    wrap(text, limit.map(|limit| limit.saturating_sub(by)))
        .iter()
        .map(|line| format!("{pad}{line}").trim_end().to_owned() + "\n")
        .collect()
}

pub fn bytes(size: u64) -> String {
    const UNITS: [&str; 4] = ["kB", "MB", "GB", "TB"];
    if size < 1000 {
        return format!("{size} B");
    }
    #[expect(clippy::cast_precision_loss, reason = "shown with one decimal")]
    let mut value = size as f64 / 1000.0;
    let mut unit = 0;
    while value >= 999.95 && unit + 1 < UNITS.len() {
        value /= 1000.0;
        unit += 1;
    }
    format!("{value:.1} {}", UNITS[unit])
}

pub fn count(number: usize, one: &str, many: &str) -> String {
    format!("{number} {}", if number == 1 { one } else { many })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escape_sequences_and_direction_changes_are_removed() {
        assert_eq!(clean("a\x1b[2Jb\nc\u{202e}d\u{9b}e\r"), "a[2Jb cde");
        assert_eq!(clean_lines("a\r\n\tb\x07"), "a\n    b");
    }

    #[test]
    fn fitting_counts_columns_not_characters() {
        assert_eq!(fit("hello", 5), "hello");
        assert_eq!(fit("hello!", 5), "hell…");
        assert_eq!(fit("日本語", 5), "日本…");
        assert_eq!(fit("abc", 0), "");
    }

    #[test]
    fn wrapping_never_exceeds_the_width_or_loses_text() {
        let text = "a fairly long sentence with averyveryverylongword inside\n    code";
        let lines = wrap(text, Some(12));
        assert!(lines.iter().all(|line| width(line) <= 12), "{lines:?}");
        assert_eq!(lines.last().unwrap(), "    code");
        let strip = |s: &str| s.replace([' ', '\n'], "");
        assert_eq!(strip(&lines.concat()), strip(text));
    }

    #[test]
    fn reflowing_keeps_commands_whole_and_ignores_colour() {
        let text = "  \x1b[32m✓\x1b[0m run `murmur-with-a-long-name` now";
        let shown = reflow(text, Some(10));
        assert_eq!(
            shown,
            "  \x1b[32m✓\x1b[0m run\n  `murmur-with-a-long-name`\n  now"
        );
        assert_eq!(
            reflow("\x1b[32mok\x1b[0m go", Some(5)),
            "\x1b[32mok\x1b[0m go"
        );
    }

    #[test]
    fn sizes_are_short() {
        assert_eq!(bytes(0), "0 B");
        assert_eq!(bytes(1_400_000), "1.4 MB");
        assert_eq!(bytes(999_999), "1.0 MB");
        assert!(bytes(u64::MAX).ends_with("TB"));
    }
}
