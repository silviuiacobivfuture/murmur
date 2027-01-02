//! Until when a limit of the plan lasts, if Claude Code says it.
//!
//! Its hooks have no field for that. But the line that it shows to the Human comes along,
//! and can have the time in it. Only that part is taken, in its own words. If there is
//! none, murmur says that it does not know, and never guesses.

use super::input::Input;
use crate::text;

/// Before the time.
const WORDS: [&str; 3] = ["resets ", "reset at ", "try again at "];
const ENDS: [&str; 5] = ["\n", "\u{b7}", "|", ". ", ";"];
const MAX: usize = 60;

pub(super) fn until(kind: &str, input: &Input) -> Option<String> {
    if kind != "rate_limit" {
        return None;
    }
    let said = [
        input.error_details.as_str(),
        input.last_assistant_message.as_deref(),
    ];
    said.into_iter().flatten().find_map(find)
}

fn find(said: &str) -> Option<String> {
    // Keeps the places of all letters.
    let small = said.to_ascii_lowercase();
    let start = WORDS.iter().filter_map(|word| small.find(word)).min()?;
    let rest = &said[start..];
    let ends = ENDS.iter().filter_map(|end| rest.find(end));
    let rest = &rest[..ends.min().unwrap_or(rest.len())];
    let rest = rest.trim().trim_end_matches('.');
    let is_time = rest.chars().any(|c| c.is_ascii_digit());
    // A longer one is a sentence about something else.
    (is_time && rest.chars().count() <= MAX).then(|| text::line(rest, MAX))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(text: &str) -> Input {
        Input {
            last_assistant_message: Some(text.into()),
            ..Input::default()
        }
    }

    #[test]
    fn only_the_words_about_the_time_are_taken() {
        let until = |text: &str| until("rate_limit", &said(text));
        let shown = "You've hit your limit \u{b7} resets 3pm (Europe/Vienna)";
        assert_eq!(until(shown).as_deref(), Some("resets 3pm (Europe/Vienna)"));
        let long = "Limit reached. Your limit will reset at 15:00. Upgrade to go on.";
        assert_eq!(until(long).as_deref(), Some("reset at 15:00"));
    }

    #[test]
    fn nothing_is_guessed() {
        for text in [
            "",
            "You've hit your limit",
            "It resets soon",
            "Claude AI usage limit reached|1760000000",
        ] {
            assert_eq!(until("rate_limit", &said(text)), None, "{text}");
        }
        let secret = format!("resets 1 {}", "secret ".repeat(20));
        assert_eq!(until("rate_limit", &said(&secret)), None);
        assert_eq!(until("server_error", &said("resets 3pm")), None);
    }
}
