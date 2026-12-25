//! Making text from other machines and agents safe to show.

use murmur_core::is_hidden;

/// Characters that are invisible but can reorder or hide the text around them.
fn is_deceptive(c: char) -> bool {
    is_hidden(c) || matches!(c, '\u{200c}' | '\u{200d}')
}

/// One line without control characters, cut to `max` characters.
pub(crate) fn one_line(text: &str, max: usize) -> String {
    let mut line = String::new();
    let mut length = 0;
    // A long text is not read to its end only to be cut.
    for word in text
        .split(|c: char| c.is_whitespace() || c.is_control())
        .take(max.saturating_mul(4))
    {
        let mut word = word.chars().filter(|c| !is_deceptive(*c)).peekable();
        if word.peek().is_none() {
            continue;
        }
        let space = (!line.is_empty()).then_some(' ');
        for c in space.into_iter().chain(word) {
            if length == max {
                line.pop();
                line.push('…');
                return line;
            }
            line.push(c);
            length += 1;
        }
    }
    line
}

#[cfg(test)]
mod tests {
    use super::one_line;

    #[test]
    fn removes_what_could_mislead() {
        assert_eq!(one_line("a\x1b[31m\nb\t\u{202e}c", 20), "a [31m b c");
        assert_eq!(one_line(" \n\u{200b}\n ", 20), "");
        assert_eq!(one_line("a\u{61c}b\u{ad}c\u{e0041}d", 20), "abcd");
    }

    #[test]
    fn cuts_by_character() {
        assert_eq!(one_line("žžžžž", 3), "žž…");
        assert_eq!(one_line("abc", 3), "abc");
    }
}
