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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_can_mislead_is_hidden() {
        let hidden = "\u{ad}\u{61c}\u{180e}\u{200b}\u{202e}\u{2066}\u{206f}\u{e0041}\u{e01ef}";
        assert!(hidden.chars().all(is_hidden));
        assert!(!"aé日 👩\u{200d}❤\u{fe0f}".chars().any(is_hidden));
    }
}
