//! The words that were found, with a little of what is around them.

use eframe::egui::{Label, TextFormat, Ui, text::LayoutJob};

use crate::{
    text::unmarked,
    theme::{self, Palette},
};

const BEFORE: usize = 50;
const MOST: usize = 170;

/// Whether all words are in a text, in any order.
pub fn has_all(text: &str, words: &str) -> bool {
    let text = text.to_lowercase();
    let words = words.to_lowercase();
    let mut all = words.split_whitespace().peekable();
    all.peek().is_some() && all.all(|word| text.contains(word))
}

fn low(letter: char) -> char {
    letter.to_lowercase().next().unwrap_or(letter)
}

/// The parts of a text, and whether each was looked for.
fn parts(text: &str, words: &str) -> Vec<(String, bool)> {
    let flat = unmarked(text)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let letters: Vec<char> = flat.chars().collect();
    let small: Vec<char> = letters.iter().map(|letter| low(*letter)).collect();
    let words = words.split_whitespace();
    let words: Vec<Vec<char>> = words.map(|word| word.chars().map(low).collect()).collect();
    let longest = |at: usize| {
        let fitting = words.iter().filter(|word| small[at..].starts_with(word));
        fitting.map(Vec::len).max().unwrap_or(0)
    };
    let first = (0..small.len()).find(|at| longest(*at) > 0);
    let start = first.unwrap_or(0).saturating_sub(BEFORE);
    let end = (start + MOST).min(letters.len());
    let mut all: Vec<(String, bool)> = Vec::new();
    let mut add = |text: String, is_it: bool| match all.last_mut() {
        Some((last, was)) if *was == is_it => last.push_str(&text),
        _ => all.push((text, is_it)),
    };
    if start > 0 {
        add("… ".into(), false);
    }
    let mut at = start;
    while at < end {
        let long = longest(at);
        let to = (at + long.max(1)).min(end);
        add(letters[at..to].iter().collect(), long > 0);
        at = to;
    }
    if end < letters.len() {
        add(" …".into(), false);
    }
    all
}

pub fn around(ui: &mut Ui, text: &str, words: &str) {
    let p = Palette::of(ui);
    let mut job = LayoutJob::default();
    (job.wrap.max_width, job.wrap.max_rows) = (ui.available_width(), 2);
    for (part, is_it) in parts(text, words) {
        let mut format = TextFormat::simple(theme::regular(theme::BODY), p.text);
        if is_it {
            format.background = p.accent.gamma_multiply(0.28);
        }
        job.append(&part, 0.0, format);
    }
    ui.add(Label::new(job).selectable(false));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_words_have_to_be_there_in_any_order() {
        assert!(has_all("Pay the Money back", "money PAY"));
        assert!(!has_all("Pay it back", "money pay"));
        assert!(!has_all("anything", "  "));
    }

    #[test]
    fn what_was_found_stands_out_and_a_long_text_is_cut_around_it() {
        let all = parts("Give the Money back", "money");
        let marked: Vec<_> = all.iter().filter(|(_, is_it)| *is_it).collect();
        assert_eq!(marked, [&("Money".to_owned(), true)]);
        let long = format!("{} money {}", "a ".repeat(100), "b ".repeat(200));
        let all = parts(&long, "money");
        assert!(all[0].0.starts_with("… "));
        assert!(all.last().is_some_and(|(last, _)| last.ends_with(" …")));
        // Letters that get longer in small, and those of several bytes.
        assert!(!parts("İstanbul ÄÖ \u{1f600} money", "money").is_empty());
    }
}
