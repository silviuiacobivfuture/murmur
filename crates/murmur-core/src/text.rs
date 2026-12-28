/// Characters that nobody sees, but that reorder the text around them, make two
/// names look alike or carry hidden text. Text from another machine must not be
/// shown with them. Joiners and the selectors for emoji are not among them,
/// because some scripts and emoji need them.
pub fn is_hidden(c: char) -> bool {
    matches!(c,
        '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{200b}' | '\u{200e}' | '\u{200f}'
        | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}'
        | '\u{fff9}'..='\u{fffb}' | '\u{e0000}'..='\u{e0fff}')
}

/// The answer to a question with choices, as Claude Code writes it: the picked
/// labels, then what was typed. If several may be picked, they are separated by
/// commas, and one that has a comma or a quote itself is quoted.
pub fn answer_text(labels: &[&str], typed: &str, several: bool) -> String {
    let typed = Some(typed.trim()).filter(|typed| !typed.is_empty());
    let all: Vec<_> = labels.iter().copied().chain(typed).collect();
    if !several {
        return all.concat();
    }
    let quoted = all.into_iter().map(|one| {
        if !one.contains([',', '"']) {
            return one.to_owned();
        }
        let mut text = String::from('"');
        for c in one.chars() {
            match c {
                '"' | '\\' => text.extend(['\\', c]),
                '\n' => text.push_str("\\n"),
                '\r' => text.push_str("\\r"),
                '\t' => text.push_str("\\t"),
                c => text.push(c),
            }
        }
        text + "\""
    });
    quoted.collect::<Vec<_>>().join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_read_as_claude_code_writes_them() {
        assert_eq!(answer_text(&["Red, dark"], "", false), "Red, dark");
        assert_eq!(answer_text(&[], " Say \"hi\" ", false), "Say \"hi\"");
        let several = answer_text(&["Red, dark", "Plain"], "Say \"hi\"\nor \\", true);
        assert_eq!(several, r#""Red, dark", Plain, "Say \"hi\"\nor \\""#);
        assert_eq!(answer_text(&["Plain"], "", true), "Plain");
    }

    #[test]
    fn only_what_can_mislead_is_hidden() {
        let hidden = "\u{ad}\u{61c}\u{180e}\u{200b}\u{202e}\u{2066}\u{206f}\u{e0041}\u{e01ef}";
        assert!(hidden.chars().all(is_hidden));
        assert!(!"aé日 👩\u{200d}❤\u{fe0f}".chars().any(is_hidden));
    }
}
