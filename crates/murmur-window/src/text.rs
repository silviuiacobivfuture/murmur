//! Turns untrusted text and raw numbers into something safe and readable.

use std::time::{SystemTime, UNIX_EPOCH};

use jiff::{Timestamp, tz::TimeZone};
use murmur_core::is_hidden;

const MINUTE: u64 = 60_000;
const HOUR: u64 = 60 * MINUTE;
const DAY: u64 = 24 * HOUR;

/// Removes characters that could hide or reorder text. Line breaks and tabs stay.
pub fn clean(text: &str) -> String {
    text.chars()
        .filter(|&c| c == '\n' || c == '\t' || !(c.is_control() || is_hidden(c)))
        .collect()
}

/// A text of an agent without the marks for code, headings and strong words, where it
/// is shown as plain text. `unmarked` in `text.js` does the same.
pub fn unmarked(text: &str) -> String {
    let text = clean(text);
    let lines = text.split('\n');
    let lines = lines.filter(|line| !line.trim_start().starts_with("```"));
    let lines = lines.map(|line| {
        let head = line.trim_start_matches('#');
        let depth = line.len() - head.len();
        let line = match head.strip_prefix(' ') {
            Some(head) if (1..=6).contains(&depth) => head,
            _ => line,
        };
        let parts = line.split('`').enumerate();
        let parts = parts.map(|(index, part)| match index % 2 {
            0 => part.replace("**", ""),
            // In code they mean something.
            _ => part.to_owned(),
        });
        parts.collect::<String>()
    });
    lines.collect::<Vec<_>>().join("\n")
}

/// `one_line` of what an agent wrote, such as the title of a task.
pub fn plain_line(text: &str, limit: usize) -> String {
    one_line(&unmarked(text), limit)
}

/// The start of a text on one line, for lists and tooltips.
pub fn one_line(text: &str, limit: usize) -> String {
    // Reading only the start keeps this cheap for very long texts.
    let start: String = text.chars().take(limit.saturating_mul(4)).collect();
    let words = clean(&start)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if words.chars().count() > limit || start.len() < text.len() {
        let mut short: String = words.chars().take(limit).collect();
        short.push('…');
        short
    } else {
        words
    }
}

/// The first `limit` letters of a text.
pub fn start(text: &str, limit: usize) -> &str {
    let end = text.char_indices().nth(limit);
    end.map_or(text, |(end, _)| &text[..end])
}

/// A cleaned text cut to at most `limit` characters, and whether it was cut.
pub fn excerpt(text: &str, limit: usize) -> (String, bool) {
    match text.char_indices().nth(limit) {
        Some((end, _)) => (clean(&text[..end]), true),
        None => (clean(text), false),
    }
}

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| {
            u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX)
        })
}

/// How long something has lasted.
pub fn span(since: u64, now: u64) -> String {
    let elapsed = now.saturating_sub(since);
    match elapsed {
        0..MINUTE => "under a minute".into(),
        MINUTE..HOUR => format!("{} min", elapsed / MINUTE),
        HOUR..DAY => match elapsed % HOUR / MINUTE {
            0 => format!("{} h", elapsed / HOUR),
            minutes => format!("{} h {minutes} min", elapsed / HOUR),
        },
        _ => plural(elapsed / DAY, "day", "days"),
    }
}

/// A state and how long it has lasted. 0 means that murmur was not there when
/// it began.
pub fn lasting(state: &str, since: u64, now: u64) -> String {
    match since {
        0 => state.to_owned(),
        _ => format!("{state} for {}", span(since, now)),
    }
}

/// When something happened, relative for today and as a date before that.
pub fn when(millis: u64, now: u64) -> String {
    match now.saturating_sub(millis) {
        0..MINUTE => "just now".into(),
        elapsed @ MINUTE..HOUR => format!("{} min ago", elapsed / MINUTE),
        elapsed @ HOUR..DAY => format!("{} h ago", elapsed / HOUR),
        elapsed if elapsed < 300 * DAY => local(millis, "%-d %b, %H:%M"),
        _ => local(millis, "%-d %b %Y"),
    }
}

/// The words of an error as a title. They begin with a small letter, which a name keeps.
pub fn sentence(words: String, names: &[&str]) -> String {
    let first = words.split(' ').next().unwrap_or_default();
    let is_word = first.chars().all(|letter| letter.is_ascii_lowercase());
    if !is_word || first == "murmur" || names.contains(&first) {
        return words;
    }
    let (first, rest) = words.split_at(first.len().min(1));
    format!("{}{rest}", first.to_uppercase())
}

/// Since when something is so: the time for today, and else the day.
pub fn since(millis: u64, now: u64) -> String {
    match day(millis) == day(now) {
        true => clock(millis),
        false => local(millis, "%-d %b"),
    }
}

/// The time of the day.
pub fn clock(millis: u64) -> String {
    local(millis, "%H:%M")
}

/// The day something was on, to compare it and to name it.
pub fn day(millis: u64) -> String {
    local(millis, "%a %-d %b %Y")
}

/// A day in words, without the year if it is this one.
pub fn day_name(millis: u64, now: u64) -> String {
    let day = day(millis);
    if day == self::day(now) {
        return "Today".into();
    }
    if day == self::day(now.saturating_sub(DAY)) {
        return "Yesterday".into();
    }
    let year = local(now, " %Y");
    day.strip_suffix(&year).unwrap_or(&day).to_owned()
}

/// The exact local date and time, for tooltips.
pub fn exact(millis: u64) -> String {
    local(millis, "%a %-d %b %Y, %H:%M:%S")
}

pub fn local(millis: u64, format: &str) -> String {
    i64::try_from(millis)
        .ok()
        .and_then(|millis| Timestamp::from_millisecond(millis).ok())
        .map_or_else(
            || "unknown time".into(),
            |time| {
                time.to_zoned_datetime(TimeZone::system())
                    .strftime(format)
                    .to_string()
            },
        )
}

/// A moment as a part of a file name.
pub fn for_file(millis: u64) -> String {
    local(millis, "%Y-%m-%d %H.%M.%S")
}

/// How this window writes what is shared with the terminal.
pub const FORMS: murmur_proto::Forms<'static> = murmur_proto::Forms {
    at: &exact,
    size: &size,
};

pub fn size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["kB", "MB", "GB", "TB", "PB"];
    if bytes < 1000 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64 / 1000.0;
    let mut unit = 0;
    while value >= 999.5 && unit < UNITS.len() - 1 {
        value /= 1000.0;
        unit += 1;
    }
    let digits = usize::from(value < 9.95);
    format!("{value:.digits$} {}", UNITS[unit])
}

pub fn latency(micros: u64) -> String {
    match micros {
        0..1000 => "under 1 ms".into(),
        1000..10_000 => format!("{:.1} ms", micros as f64 / 1000.0),
        10_000..1_000_000 => format!("{} ms", micros / 1000),
        _ => format!("{:.1} s", micros as f64 / 1_000_000.0),
    }
}

/// At most two digits after the point, and none that say nothing.
pub fn short_number(number: f64) -> String {
    let text = format!("{number:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

pub fn plural(count: u64, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `way.mjs` of the page tries the same.
    #[test]
    fn a_text_of_an_agent_loses_its_marks_but_not_what_is_in_code() {
        for (written, shown) in [
            ("Run `a**b` and **wait**", "Run a**b and wait"),
            ("# Why\n```sh\nls\n```", "Why\nls"),
            ("#12 is `ready`", "#12 is ready"),
            ("2 * 3", "2 * 3"),
        ] {
            assert_eq!(unmarked(written), shown);
        }
    }

    #[test]
    fn hidden_and_control_characters_are_removed() {
        assert_eq!(clean("a\u{1b}[31mb\r\n\tc\0"), "a[31mb\n\tc");
        assert_eq!(clean("invoice\u{202e}fdp.exe"), "invoicefdp.exe");
        assert_eq!(clean("a\u{61c}b\u{ad}c\u{180e}d\u{206f}e"), "abcde");
    }

    #[test]
    fn long_text_becomes_one_short_line() {
        assert_eq!(one_line("one\n\n  two", 20), "one two");
        assert_eq!(one_line("abcdef", 3), "abc…");
        assert_eq!(one_line(&"x ".repeat(1_000_000), 5), "x x x…");
        assert_eq!(excerpt("héllo", 2), ("hé".into(), true));
    }

    #[test]
    fn times_and_sizes_read_naturally() {
        let now = 100 * DAY;
        assert_eq!(span(now - 5_000, now), "under a minute");
        assert_eq!(span(now - 200 * MINUTE, now), "3 h 20 min");
        assert_eq!(span(now - DAY, now), "1 day");
        assert_eq!(span(now + DAY, now), "under a minute");
        assert_eq!(lasting("offline", now - DAY, now), "offline for 1 day");
        assert_eq!(lasting("offline", 0, now), "offline");
        assert_eq!(when(now - 5 * MINUTE, now), "5 min ago");
        assert_eq!(when(u64::MAX, now), "just now");
        assert_eq!(size(999), "999 B");
        assert_eq!(size(1_500), "1.5 kB");
        assert_eq!(size(999_999), "1.0 MB");
        assert_eq!(size(u64::MAX), "18447 PB");
        assert_eq!(latency(4_200), "4.2 ms");
    }
}
