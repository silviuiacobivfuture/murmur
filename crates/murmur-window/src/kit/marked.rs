//! Sentences that name a command.

use eframe::egui::{
    Color32, FontId, Ui,
    text::{LayoutJob, TextFormat},
};

use crate::theme::{self, Palette};

/// The words with each command in the font of code, and without the marks around it.
pub(super) fn marked(ui: &Ui, words: &str, size: f32, line: Option<f32>) -> LayoutJob {
    let p = Palette::of(ui);
    let color = if size < theme::BODY { p.faint } else { p.soft };
    colored(ui, words, (size, color), line)
}

/// The same in a colour of its own.
pub(super) fn colored(
    ui: &Ui,
    words: &str,
    (size, color): (f32, Color32),
    line: Option<f32>,
) -> LayoutJob {
    let p = Palette::of(ui);
    let mut job = LayoutJob::default();
    for (part, is_code) in parts(words) {
        let (font, color) = match is_code {
            true => (FontId::monospace(size - 1.0), p.text),
            false => (theme::regular(size), color),
        };
        let format = TextFormat {
            line_height: line,
            ..TextFormat::simple(font, color)
        };
        job.append(part, 0.0, format);
    }
    job
}

/// A mark without a partner is a sign like any other.
fn parts(words: &str) -> Vec<(&str, bool)> {
    if words.matches('`').count() % 2 == 1 {
        return vec![(words, false)];
    }
    let parts = words.split('`').enumerate();
    let parts = parts.map(|(place, part)| (part, place % 2 == 1));
    parts.filter(|(part, _)| !part.is_empty()).collect()
}

#[cfg(test)]
mod tests {
    use super::parts;

    #[test]
    fn only_what_is_between_two_marks_is_a_command() {
        assert_eq!(parts("Plain"), [("Plain", false)]);
        let all = [("Run ", false), ("murmur web", true), (" here", false)];
        assert_eq!(parts("Run `murmur web` here"), all);
        assert_eq!(parts("`claude`"), [("claude", true)]);
        assert_eq!(parts("One ` alone"), [("One ` alone", false)]);
    }
}
