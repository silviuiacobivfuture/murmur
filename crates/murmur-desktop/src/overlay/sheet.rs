//! A card while it is laid out: what will be painted, and where it can be pressed. Its
//! height is known only at the end.

use tiny_skia::{PathBuilder, Pixmap};

use super::{
    font::{Font, Style},
    press::Press,
};
use crate::paint::{Area, Canvas, Ink, rounded};

pub(super) const WIDTH: f32 = 360.0;
/// Inside a card.
pub(super) const INSET: f32 = 14.0;
/// Between two cards.
pub(super) const GAP: f32 = 8.0;
pub(super) const RADIUS: f32 = 14.0;

/// As in the dark theme of the window.
pub(super) mod ink {
    use crate::paint::Ink;

    pub const CARD: Ink = (28, 30, 36, 250);
    pub const EDGE: Ink = (255, 255, 255, 34);
    pub const RAISED: Ink = (46, 49, 58, 255);
    pub const TRACK: Ink = (255, 255, 255, 40);
    pub const TEXT: Ink = (236, 238, 242, 255);
    pub const SOFT: Ink = (179, 184, 195, 255);
    pub const ACCENT: Ink = (130, 170, 245, 255);
    pub const GOOD: Ink = (122, 196, 187, 255);
    pub const WARN: Ink = (233, 190, 110, 255);
    pub const BAD: Ink = (240, 134, 154, 255);
    pub const ON_LIGHT: Ink = (22, 24, 29, 255);
}

pub(super) const TITLE: Style = Style {
    size: 14.0,
    weight: 640.0,
};
pub(super) const TEXT: Style = Style {
    size: 13.0,
    weight: 410.0,
};
pub(super) const WORD: Style = Style {
    size: 13.0,
    weight: 580.0,
};

/// Each has its own shape, so that none is told apart by its colour alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Mark {
    Up,
    Down,
    Done,
    Failed,
    Stopped,
    Asks,
    News,
    Close,
}

enum Op {
    Text(String, Style, f32, f32, Ink),
    Area(Area, f32, Ink),
    Mark(Mark, f32, f32, f32, Ink),
}

/// Where a card can be pressed.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Hit {
    pub area: Area,
    pub press: Press,
}

impl Hit {
    pub fn has(&self, (x, y): (f32, f32)) -> bool {
        let (left, top, width, height) = self.area;
        (left..left + width).contains(&x) && (top..top + height).contains(&y)
    }
}

pub(super) struct Sheet<'a> {
    pub font: &'a Font,
    ops: Vec<Op>,
    pub hits: Vec<Hit>,
    /// How far down it goes.
    pub y: f32,
}

impl<'a> Sheet<'a> {
    pub fn new(font: &'a Font) -> Self {
        Self {
            font,
            ops: Vec::new(),
            hits: Vec::new(),
            y: INSET,
        }
    }

    /// `y` is the top of its line.
    pub fn text(&mut self, text: &str, style: Style, x: f32, y: f32, ink: Ink) {
        // Puts small letters in the middle of a line of 1.35.
        let baseline = y + style.size * 1.03;
        let op = Op::Text(text.to_owned(), style, x, baseline, ink);
        self.ops.push(op);
    }

    pub fn right(&mut self, text: &str, style: Style, end: f32, y: f32, ink: Ink) -> f32 {
        let x = end - self.font.width(text, style);
        self.text(text, style, x, y, ink);
        x
    }

    pub fn area(&mut self, area: Area, radius: f32, ink: Ink) {
        self.ops.push(Op::Area(area, radius, ink));
    }

    pub fn mark(&mut self, mark: Mark, x: f32, y: f32, size: f32, ink: Ink) {
        self.ops.push(Op::Mark(mark, x, y, size, ink));
    }

    /// A part of `part` is done.
    pub fn bar(&mut self, x: f32, y: f32, width: f32, part: f32, ink: Ink) {
        const HIGH: f32 = 4.0;
        self.area((x, y, width, HIGH), HIGH / 2.0, ink::TRACK);
        let part = part.clamp(0.0, 1.0);
        if part > 0.0 {
            let done = (width * part).max(HIGH);
            self.area((x, y, done, HIGH), HIGH / 2.0, ink);
        }
    }

    /// Buttons in one row from the left. The first one is filled if `filled`.
    pub fn buttons(&mut self, x: f32, all: &[(&str, Press)], filled: bool) {
        const HIGH: f32 = 30.0;
        let mut x = x;
        for (index, (word, press)) in all.iter().enumerate() {
            let width = self.font.width(word, WORD) + 24.0;
            let area = (x, self.y, width, HIGH);
            let (ground, ink) = match filled && index == 0 {
                true => (ink::TEXT, ink::ON_LIGHT),
                false => (ink::RAISED, ink::TEXT),
            };
            self.area(area, 9.0, ground);
            self.text(word, WORD, x + 12.0, self.y + 6.5, ink);
            self.hit(area, press.clone());
            x += width + 8.0;
        }
        self.y += HIGH;
    }

    pub fn hit(&mut self, area: Area, press: Press) {
        self.hits.push(Hit { area, press });
    }

    /// Paints it on a stack of cards, `top` points from its upper edge.
    pub fn paint(&self, canvas: &mut Canvas, top: f32) {
        let all = (0.0, top, WIDTH, self.y);
        canvas.fill(rounded(all, RADIUS), ink::CARD);
        let inside = (0.5, top + 0.5, WIDTH - 1.0, self.y - 1.0);
        canvas.line(rounded(inside, RADIUS - 0.5), ink::EDGE, 1.0);
        for op in &self.ops {
            match op {
                Op::Text(text, style, x, y, ink) => {
                    canvas.fill(self.font.path(text, *style, *x, top + y), *ink);
                }
                Op::Area((x, y, width, height), radius, ink) => {
                    canvas.fill(rounded((*x, top + y, *width, *height), *radius), *ink);
                }
                Op::Mark(mark, x, y, size, ink) => {
                    paint_mark(canvas, *mark, (*x, top + y), *size, *ink);
                }
            }
        }
    }
}

fn paint_mark(canvas: &mut Canvas, mark: Mark, (left, top): (f32, f32), size: f32, ink: Ink) {
    let r = size / 2.0;
    let (x, y) = (left + r, top + r);
    let at = |dx: f32, dy: f32| (x + dx * r, y + dy * r);
    let mut path = PathBuilder::new();
    let mut lines = |all: &[&[(f32, f32)]]| {
        for line in all {
            for (index, (dx, dy)) in line.iter().enumerate() {
                let (x, y) = at(*dx, *dy);
                match index {
                    0 => path.move_to(x, y),
                    _ => path.line_to(x, y),
                }
            }
        }
    };
    let is_full = matches!(mark, Mark::Done | Mark::Failed | Mark::Stopped | Mark::Asks);
    match mark {
        Mark::Up => lines(&[
            &[(0.0, 0.5), (0.0, -0.5)],
            &[(-0.4, -0.1), (0.0, -0.5), (0.4, -0.1)],
        ]),
        Mark::Down => lines(&[
            &[(0.0, -0.5), (0.0, 0.5)],
            &[(-0.4, 0.1), (0.0, 0.5), (0.4, 0.1)],
        ]),
        Mark::Done => lines(&[&[(-0.42, 0.02), (-0.1, 0.34), (0.44, -0.3)]]),
        Mark::Failed | Mark::Close => {
            lines(&[
                &[(-0.35, -0.35), (0.35, 0.35)],
                &[(0.35, -0.35), (-0.35, 0.35)],
            ]);
        }
        Mark::Stopped => lines(&[&[(-0.4, 0.0), (0.4, 0.0)]]),
        Mark::Asks => lines(&[&[(0.0, -0.5), (0.0, 0.1)], &[(0.0, 0.48), (0.0, 0.5)]]),
        Mark::News => lines(&[&[(0.0, -0.05), (0.0, 0.45)], &[(0.0, -0.45), (0.0, -0.43)]]),
    }
    let drawn = path.finish();
    match mark {
        Mark::Close => canvas.line(drawn, ink, 1.5),
        _ if is_full => {
            canvas.fill(PathBuilder::from_circle(x, y, r), ink);
            canvas.line(drawn, ink::ON_LIGHT, 1.7);
        }
        _ => {
            canvas.line(PathBuilder::from_circle(x, y, r - 0.8), ink, 1.5);
            canvas.line(drawn, ink, 1.6);
        }
    }
}

/// Cards below each other as one picture.
pub(crate) struct Picture {
    pub pixels: Pixmap,
    /// In points.
    pub size: (f32, f32),
    /// Each card with its number.
    pub cards: Vec<(u64, Area)>,
    pub hits: Vec<(u64, Hit)>,
}

/// `None` if there is no card, or no memory.
pub(super) fn picture(sheets: &[(u64, Sheet<'_>)], scale: f32) -> Option<Picture> {
    let heights = sheets.iter().map(|(_, sheet)| sheet.y + GAP);
    let height = heights.sum::<f32>() - GAP;
    if sheets.is_empty() {
        return None;
    }
    let pixels = |length: f32| (length * scale).ceil().clamp(1.0, 8192.0) as u16;
    let mut canvas = Canvas::new((pixels(WIDTH), pixels(height)), scale)?;
    let (mut cards, mut hits, mut top) = (Vec::new(), Vec::new(), 0.0);
    for (card, sheet) in sheets {
        sheet.paint(&mut canvas, top);
        cards.push((*card, (0.0, top, WIDTH, sheet.y)));
        for hit in &sheet.hits {
            let (x, y, width, height) = hit.area;
            let area = (x, y + top, width, height);
            let press = hit.press.clone();
            hits.push((*card, Hit { area, press }));
        }
        top += sheet.y + GAP;
    }
    Some(Picture {
        pixels: canvas.pixmap,
        size: (WIDTH, height),
        cards,
        hits,
    })
}
