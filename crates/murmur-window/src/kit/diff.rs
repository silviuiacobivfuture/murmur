//! What differs between two texts, line by line, as in the page's `context/diff.js`.

use eframe::egui::{FontId, Label, Layout, RichText, Ui};

use super::details;
use crate::{
    text,
    theme::{self, Palette},
};

/// Lines that did not change and are far from a change are only counted.
const NEAR: usize = 1;

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Line {
    Same(String),
    Gone(String),
    New(String),
    /// As many lines that stay the same.
    Folded(usize),
}

impl Line {
    fn is_change(&self) -> bool {
        matches!(self, Self::Gone(_) | Self::New(_))
    }
}

/// All lines of both, in their order.
pub fn compare(before: &str, after: &str) -> Vec<Line> {
    let old: Vec<&str> = before.lines().collect();
    let new: Vec<&str> = after.lines().collect();
    // The most lines that both have, from each place to the end.
    let width = new.len() + 1;
    let mut common = vec![0_u16; (old.len() + 1) * width];
    for i in (0..old.len()).rev() {
        for j in (0..new.len()).rev() {
            common[i * width + j] = match old[i] == new[j] {
                true => common[(i + 1) * width + j + 1].saturating_add(1),
                false => common[(i + 1) * width + j].max(common[i * width + j + 1]),
            };
        }
    }
    let mut lines = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < old.len() || j < new.len() {
        if i < old.len() && j < new.len() && old[i] == new[j] {
            lines.push(Line::Same(old[i].into()));
            (i, j) = (i + 1, j + 1);
        } else if i < old.len()
            && (j == new.len() || common[(i + 1) * width + j] >= common[i * width + j + 1])
        {
            lines.push(Line::Gone(old[i].into()));
            i += 1;
        } else {
            lines.push(Line::New(new[j].into()));
            j += 1;
        }
    }
    lines
}

/// The same with runs of equal lines folded.
pub fn folded(lines: &[Line]) -> Vec<Line> {
    let is_near = |index: usize| {
        let end = (index + NEAR + 1).min(lines.len());
        lines[index.saturating_sub(NEAR)..end]
            .iter()
            .any(Line::is_change)
    };
    let mut folded = Vec::new();
    let mut run: Vec<&Line> = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        if is_near(index) {
            end_run(&mut folded, &mut run);
            folded.push(line.clone());
        } else {
            run.push(line);
        }
    }
    end_run(&mut folded, &mut run);
    folded
}

fn end_run(folded: &mut Vec<Line>, run: &mut Vec<&Line>) {
    match run.as_slice() {
        [] => {}
        // One line takes no more room than its count.
        [one] => folded.push((*one).clone()),
        more => folded.push(Line::Folded(more.len())),
    }
    run.clear();
}

/// Shows what changes from one text to the other.
pub fn diff(ui: &mut Ui, before: &str, after: &str) {
    let lines = compare(&text::clean(before), &text::clean(after));
    let count = |is: fn(&Line) -> bool| lines.iter().filter(|line| is(line)).count() as u64;
    let new = count(|line| matches!(line, Line::New(_)));
    let gone = count(|line| matches!(line, Line::Gone(_)));
    if new + gone == 0 {
        details(ui, "Both texts are the same.");
        return;
    }
    let new = (new > 0).then(|| text::plural(new, "new line", "new lines"));
    let gone = (gone > 0).then(|| text::plural(gone, "line goes", "lines go"));
    let changes: Vec<_> = new.into_iter().chain(gone).collect();
    details(ui, changes.join(", "));
    changed(ui, &folded(&lines), &theme::regular(theme::BODY));
}

/// The lines with their signs. What goes is also struck through.
pub fn changed(ui: &mut Ui, lines: &[Line], font: &FontId) {
    let p = Palette::of(ui);
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        for line in lines {
            let (sign, words, color) = match line {
                Line::Same(words) => ("", words, p.text),
                Line::Gone(words) => ("−", words, p.bad),
                Line::New(words) => ("+", words, p.good),
                Line::Folded(count) => {
                    details(ui, format!("{count} lines stay the same"));
                    continue;
                }
            };
            let is_gone = sign == "−";
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let column = eframe::egui::vec2(12.0, 20.0);
                let middle = Layout::top_down(eframe::egui::Align::Center);
                ui.allocate_ui_with_layout(column, middle, |ui| {
                    ui.label(
                        RichText::new(sign)
                            .font(theme::bold(theme::BODY))
                            .color(color),
                    );
                });
                let mut words = RichText::new(words).font(font.clone()).color(color);
                if is_gone {
                    words = words.strikethrough();
                }
                ui.add(Label::new(words).wrap());
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn signs(before: &str, after: &str) -> String {
        let lines = folded(&compare(before, after));
        let sign = |line: &Line| match line {
            Line::Same(words) => format!(" {words}"),
            Line::Gone(words) => format!("-{words}"),
            Line::New(words) => format!("+{words}"),
            Line::Folded(count) => format!("={count}"),
        };
        lines.iter().map(sign).collect::<Vec<_>>().join("|")
    }

    // `tests/context.mjs` of the page has the same ones.
    #[test]
    fn it_shows_what_goes_and_what_is_new() {
        assert_eq!(signs("a\nb\nc", "a\nx\nc"), " a|-b|+x| c");
        assert_eq!(signs("", "a\nb"), "+a|+b");
        assert_eq!(signs("a", ""), "-a");
        assert_eq!(signs("a\nb\nc\nd\ne", "a\nb\nc\nd\nx"), "=3| d|-e|+x");
        assert_eq!(signs("a\nb\nc", "a\nb\nc\nd"), "=2| c|+d");
        assert_eq!(signs("a\nb\nc", "x\nb\nc"), "-a|+x| b| c");
        assert_eq!(signs("a\nb", "a\nb"), "=2");
    }
}
