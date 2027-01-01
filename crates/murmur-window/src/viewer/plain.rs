//! Texts: code with colours and the numbers of its lines, and all others as they are.

use std::{ops::Range, sync::Arc};

use eframe::egui::{
    self, Align, Color32, FontId, Galley, Label, Pos2, Rect, Sense, Stroke, StrokeKind, TextFormat,
    Ui, UiBuilder, Vec2,
    text::{CCursor, LayoutJob},
    text_selection::LabelSelectionState,
    vec2,
};

use super::{
    colours::{Colour, Ink, colours_of},
    stage::{Manner, Stage},
    tall::Tall,
    words::hits_in,
};
use crate::{
    text,
    theme::{self, Palette},
};

/// A longer line is laid out in parts, which takes as long as they have letters.
const LONGEST: usize = 4000;
/// Above the first line and below the last.
const PAD: f32 = 16.0;

pub struct Plain {
    pub stage: Stage,
    text: String,
    /// The lines, and the number of each. Parts of one line have the same.
    lines: Vec<(Range<usize>, usize)>,
    /// Only code has them.
    colours: Option<Vec<Colour>>,
    hits: Vec<Range<usize>>,
    now: usize,
    /// For the width that they were laid out for.
    tall: Option<(f32, Tall)>,
    /// In letters, for code.
    widest: usize,
    /// The one that was found has to be brought into view.
    seeks: bool,
}

fn lines_of(text: &str) -> Vec<(Range<usize>, usize)> {
    let mut lines = Vec::new();
    let mut at = 0;
    for (number, line) in text.split('\n').enumerate() {
        let end = at + line.len();
        let mut from = at;
        while end - from > LONGEST {
            let mut until = from + LONGEST;
            while !text.is_char_boundary(until) {
                until -= 1;
            }
            let space = text[from..until].rfind(' ');
            let until = space.map_or(until, |space| from + space + 1);
            lines.push((from..until, number));
            from = until;
        }
        lines.push((from..end, number));
        at = end + 1;
    }
    // The last end of a line begins no other one.
    if lines.len() > 1 && lines.last().is_some_and(|(line, _)| line.is_empty()) {
        lines.pop();
    }
    lines
}

impl Plain {
    pub fn new(source: &str, language: Option<&str>) -> Self {
        let text = text::clean(source);
        let lines = lines_of(&text);
        let wide = |line: &Range<usize>| -> usize {
            let signs = text[line.clone()].chars();
            let wide = signs.map(|sign| match sign {
                '\t' => 4,
                // Signs of Asia take the place of two.
                sign if sign >= '\u{1100}' => 2,
                _ => 1,
            });
            wide.sum()
        };
        Self {
            stage: Stage::new(),
            colours: language.map(|language| colours_of(&text, language)),
            widest: lines.iter().map(|(line, _)| wide(line)).max().unwrap_or(0),
            hits: Vec::new(),
            now: 0,
            tall: None,
            seeks: false,
            lines,
            text,
        }
    }

    pub fn find(&mut self, words: &str) -> usize {
        self.hits = hits_in(&self.text, words);
        self.hits.len()
    }

    pub fn go_to_hit(&mut self, number: usize) {
        (self.now, self.seeks) = (number, true);
    }

    fn format(&self) -> (FontId, f32) {
        match self.colours {
            Some(_) => (FontId::monospace(theme::SMALL), theme::MONO_LINE),
            None => (theme::regular(theme::BODY), theme::LINE),
        }
    }

    /// How high each line is, as far as the widths of its letters tell.
    fn measure(&self, ui: &Ui, width: f32) -> Tall {
        let (font, height) = self.format();
        if self.colours.is_some() {
            return Tall::new(vec![height; self.lines.len()]);
        }
        let rows = |line: &Range<usize>, fonts: &mut egui::epaint::text::FontsView<'_>| {
            let signs = self.text[line.clone()].chars();
            let wide: f32 = signs.map(|sign| fonts.glyph_width(&font, sign)).sum();
            (wide / width).ceil().max(1.0) * height
        };
        let lines = self.lines.iter();
        Tall::new(ui.fonts_mut(|fonts| lines.map(|(line, _)| rows(line, fonts)).collect()))
    }

    pub fn show(&mut self, ui: &mut Ui) {
        let is_code = self.colours.is_some();
        let small = theme::is_narrow(ui.ctx());
        let side = if small { 16.0 } else { 24.0 };
        let room = ui.available_width();
        let (font, _) = self.format();
        let letter = ui.fonts_mut(|fonts| fonts.glyph_width(&font, '0'));
        // The numbers stay at the left.
        let numbers = match is_code {
            true => {
                let signs = self
                    .lines
                    .last()
                    .map_or(1, |(_, number)| (number + 1).to_string().len());
                let least = if small { 44.0 } else { 60.0 };
                (signs as f32 * letter + 24.0).max(least)
            }
            false => 0.0,
        };
        let (left, width) = match is_code {
            true => (numbers, f32::INFINITY),
            false => {
                let width = room.min(theme::WIDEST) - 2.0 * side;
                ((room - width) / 2.0, width)
            }
        };
        if self.tall.as_ref().is_none_or(|(known, _)| *known != width) {
            self.tall = Some((width, self.measure(ui, width)));
        }
        let Some((_, tall)) = self.tall.take() else {
            return;
        };
        let inside = match is_code {
            true => (numbers + self.widest as f32 * letter + 24.0).max(room),
            false => room,
        };
        self.seek(&tall, left, letter);
        let size = vec2(inside, tall.height() + 2.0 * PAD);
        let mut stage = std::mem::replace(&mut self.stage, Stage::new());
        let seen = stage.show(ui, Manner::plain("Text"), |ui, seen| {
            let (all, _) = ui.allocate_exact_size(size, Sense::hover());
            let parts = tall.between(seen.top() - PAD, seen.bottom() - PAD);
            let mut known = Vec::new();
            for part in parts.clone() {
                let at = all.min + vec2(left, PAD + tall.top(part));
                known.push((part, self.line(ui, part, at, width, &font)));
            }
            if is_code {
                let corner = ui.clip_rect().min;
                self.numbers(
                    ui,
                    parts,
                    &tall,
                    Pos2::new(corner.x, all.top()),
                    numbers,
                    &font,
                );
            }
            known
        });
        self.stage = stage;
        let mut tall = tall;
        if tall.learn(&seen) {
            ui.ctx().request_repaint();
        }
        self.tall = Some((width, tall));
    }

    /// Brings what was found into the middle.
    fn seek(&mut self, tall: &Tall, left: f32, letter: f32) {
        if !std::mem::take(&mut self.seeks) {
            return;
        }
        let Some(hit) = self.hits.get(self.now) else {
            return;
        };
        let line = self
            .lines
            .partition_point(|(line, _)| line.start <= hit.start);
        let line = line.saturating_sub(1);
        let top = PAD + tall.top(line);
        let (mut from, mut wide) = (left, 1.0);
        if self.colours.is_some() {
            let before = self.text[self.lines[line].0.start..hit.start]
                .chars()
                .count();
            from += before as f32 * letter;
            wide = self.text[hit.clone()].chars().count() as f32 * letter;
        }
        let size = vec2(wide, tall.top(line + 1) - tall.top(line));
        let part = Rect::from_min_size(Pos2::new(from, top), size);
        self.stage.inside.y = self.stage.inside.y.max(tall.height() + 2.0 * PAD);
        self.stage.reveal(part);
    }

    fn job(&self, line: &Range<usize>, font: &FontId, p: &Palette) -> LayoutJob {
        let mut job = LayoutJob::default();
        let plain = TextFormat {
            line_height: Some(self.format().1),
            ..TextFormat::simple(font.clone(), p.text)
        };
        let colours = self.colours.as_deref().unwrap_or_default();
        let mut colour = colours.partition_point(|(at, _)| at.end <= line.start);
        let mut hit = self.hits.partition_point(|at| at.end <= line.start);
        let mut at = line.start;
        while at < line.end {
            while colours.get(colour).is_some_and(|(of, _)| of.end <= at) {
                colour += 1;
            }
            while self.hits.get(hit).is_some_and(|of| of.end <= at) {
                hit += 1;
            }
            let (mut format, mut until) = (plain.clone(), line.end);
            if let Some((of, ink)) = colours.get(colour) {
                let is_in = of.start <= at;
                until = until.min(if is_in { of.end } else { of.start });
                if is_in {
                    format.color = color_of(*ink, p);
                    format.italics = *ink == Ink::Note;
                }
            }
            if let Some(of) = self.hits.get(hit) {
                let is_in = of.start <= at;
                until = until.min(if is_in { of.end } else { of.start });
                if is_in {
                    (format.background, format.color) = (p.warn, p.page);
                }
            }
            job.append(&self.text[at..until], 0.0, format);
            at = until;
        }
        if line.is_empty() {
            job.append("", 0.0, plain);
        }
        job
    }

    /// Returns how high it is.
    fn line(&self, ui: &mut Ui, part: usize, at: Pos2, width: f32, font: &FontId) -> f32 {
        let p = Palette::of(ui);
        let (line, _) = &self.lines[part];
        let job = self.job(line, font, &p);
        let space = Rect::from_min_size(at, Vec2::new(width.min(1e6), 1e6));
        let builder = UiBuilder::new()
            .id_salt(part)
            .max_rect(space)
            .layout(egui::Layout::top_down(Align::Min));
        let mut inside = ui.new_child(builder);
        let label = Label::new(job).selectable(true);
        let label = match self.colours {
            Some(_) => label.extend(),
            None => label.wrap(),
        };
        let (corner, galley, response) = label.layout_in_ui(&mut inside);
        let said = &self.text[line.clone()];
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, said));
        let found = self
            .hits
            .get(self.now)
            .filter(|hit| hit.start < line.end && hit.end > line.start);
        let marked = found.map(|hit| around(&self.text, line, hit, corner, &galley));
        LabelSelectionState::label_text_selection(
            ui,
            &response,
            corner,
            galley.clone(),
            p.text,
            Stroke::NONE,
        );
        for rect in marked.into_iter().flatten() {
            let stroke = Stroke::new(2.0, p.accent);
            ui.painter()
                .rect_stroke(rect.expand(1.0), 2.0, stroke, StrokeKind::Outside);
        }
        galley.size().y
    }

    fn numbers(
        &self,
        ui: &Ui,
        parts: Range<usize>,
        tall: &Tall,
        corner: Pos2,
        width: f32,
        font: &FontId,
    ) {
        let p = Palette::of(ui);
        let seen = ui.clip_rect();
        let strip = Rect::from_min_size(seen.min, vec2(width, seen.height()));
        ui.painter().rect_filled(strip, 0.0, p.page);
        for part in parts {
            let (_, number) = self.lines[part];
            if part > 0 && self.lines[part - 1].1 == number {
                continue;
            }
            let at = corner + vec2(width - 12.0, PAD + tall.top(part) + theme::MONO_LINE / 2.0);
            let number = (number + 1).to_string();
            let painter = ui.painter();
            painter.text(
                at,
                egui::Align2::RIGHT_CENTER,
                number,
                font.clone(),
                p.faint,
            );
        }
    }
}

fn color_of(ink: Ink, p: &Palette) -> Color32 {
    match ink {
        Ink::Note => p.faint,
        Ink::Text | Ink::Added => p.good,
        Ink::Number => p.warn,
        Ink::Word => p.accent,
        Ink::Removed => p.bad,
    }
}

/// Where something that was found is on the screen, once for each row that it is in.
fn around(
    text: &str,
    line: &Range<usize>,
    hit: &Range<usize>,
    corner: Pos2,
    galley: &Arc<Galley>,
) -> Vec<Rect> {
    let count = |until: usize| {
        text[line.start..until.clamp(line.start, line.end)]
            .chars()
            .count()
    };
    let place = |index: usize| galley.pos_from_cursor(CCursor::new(index));
    let (from, until) = (place(count(hit.start)), place(count(hit.end)));
    let all = match (from.top() - until.top()).abs() < 1.0 {
        true => vec![from.union(until)],
        // It goes on in the next row.
        false => vec![
            Rect::from_min_max(from.min, Pos2::new(galley.size().x, from.bottom())),
            Rect::from_min_max(Pos2::new(0.0, until.top()), until.max),
        ],
    };
    all.into_iter()
        .map(|rect| rect.translate(corner.to_vec2()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_line_is_cut_into_parts_of_the_same_number() {
        let text = format!("a\n{}\nb\n", "ü word ".repeat(2000));
        let lines = lines_of(&text);
        assert!(lines.len() > 5);
        assert_eq!(lines.first().unwrap(), &(0..1, 0));
        assert_eq!(lines.last().unwrap().1, 2);
        assert!(
            lines
                .iter()
                .all(|(line, _)| text.get(line.clone()).is_some())
        );
        assert_eq!(lines_of(""), [(0..0, 0)]);
        assert_eq!(lines_of("a\n\n").len(), 2);
    }
}
