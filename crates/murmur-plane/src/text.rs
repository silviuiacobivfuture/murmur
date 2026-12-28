//! Everything that Plane sends was written by somebody. It is shortened, and
//! freed of characters that could mislead whoever reads it.

use murmur_core::is_hidden;

/// The longest name that is kept. Plane itself allows 255 characters.
pub(crate) const NAME: usize = 500;

/// One line without control characters, of at most `limit` characters.
pub(crate) fn line(text: &str, limit: usize) -> String {
    let clean: String = text
        .chars()
        .filter(|c| !is_hidden(*c))
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(limit)
        .collect();
    clean.trim().to_owned()
}

/// Several lines without other control characters.
pub(crate) fn lines(text: &str) -> String {
    text.chars()
        .filter(|c| !is_hidden(*c) && (!c.is_control() || matches!(c, '\n' | '\t')))
        .collect()
}

/// Shortens to at most `limit` bytes, between two characters. Says whether it had to.
pub(crate) fn cut(text: &mut String, limit: usize) -> bool {
    if text.len() <= limit {
        return false;
    }
    text.truncate(text.floor_char_boundary(limit));
    true
}

/// Makes a value safe for the path or the query of an address.
pub(crate) fn encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_are_cleaned_and_shortened() {
        assert_eq!(line(" a\x1b[2J\nb\u{202e}c ", 100), "a [2J bc");
        assert_eq!(line("abcdef", 3), "abc");
        assert_eq!(lines("a\r\n\tb\u{7}"), "a\n\tb");
        let mut text = "aé".to_owned();
        assert!(cut(&mut text, 2));
        assert_eq!(text, "a");
        assert_eq!(encode("a b/ș&=1"), "a%20b%2F%C8%99%26%3D1");
    }
}
