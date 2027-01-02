//! Draws the badge into memory.

use tiny_skia::{Path, PathBuilder, Pixmap};

use super::{
    layout::{HEIGHT, ICON, INSET, Layout, TEXT, glyph},
    state::{Mark, View},
};
use crate::paint::{Canvas, rounded};

const BACKGROUND: (u8, u8, u8, u8) = (22, 21, 32, 245);
const EDGE: (u8, u8, u8, u8) = (255, 255, 255, 34);
const TRACK: (u8, u8, u8, u8) = (255, 255, 255, 40);
const TITLE: (u8, u8, u8, u8) = (236, 237, 245, 255);
const DETAIL: (u8, u8, u8, u8) = (163, 167, 190, 255);
const TEAL: (u8, u8, u8, u8) = (122, 196, 187, 255);
const AMBER: (u8, u8, u8, u8) = (233, 190, 110, 255);
const ROSE: (u8, u8, u8, u8) = (240, 134, 154, 255);
const INK: (u8, u8, u8, u8) = (22, 21, 32, 255);

/// Centre of the icon on both axes.
const CENTRE: f32 = INSET + ICON / 2.0;

/// Pixel size of a badge at a scale.
pub(super) fn size(layout: &Layout, scale: f32) -> (u16, u16) {
    let pixels = |length: f32| (length * scale).ceil().clamp(1.0, 4096.0) as u16;
    (pixels(layout.width), pixels(HEIGHT))
}

/// Returns `None` only if there is no memory for it.
pub(super) fn draw(view: &View, layout: &Layout, scale: f32) -> Option<Pixmap> {
    let (width, height) = size(layout, scale);
    let mut canvas = Canvas::new((width, height), scale)?;
    let (w, h) = (f32::from(width) / scale, f32::from(height) / scale);
    canvas.fill(rounded((0.0, 0.0, w, h), h / 2.0), BACKGROUND);
    canvas.line(
        rounded((0.5, 0.5, w - 1.0, h - 1.0), (h - 1.0) / 2.0),
        EDGE,
        1.0,
    );
    icon(&mut canvas, view);
    // Centres lower-case letters, which is what names are made of.
    let baseline = HEIGHT / 2.0 + TEXT * 0.29;
    text(&mut canvas, &layout.title, layout.title_x, baseline, TITLE);
    let detail = match view.mark {
        Mark::Failed => ROSE,
        Mark::Approval => AMBER,
        Mark::Active | Mark::Done => DETAIL,
    };
    text(&mut canvas, &view.detail, layout.detail_x, baseline, detail);
    Some(canvas.pixmap)
}

/// Each mark has its own shape, so that none is told apart by colour alone:
/// a ring that fills up, a full disc, a cross and an exclamation mark.
fn icon(canvas: &mut Canvas, view: &View) {
    let radius = ICON / 2.0;
    match view.mark {
        Mark::Active => {
            let ring = radius - 1.0;
            canvas.line(arc(ring, 1.0), TRACK, 2.0);
            if let Some(progress) = view.progress.filter(|progress| *progress > 0.0) {
                canvas.line(arc(ring, progress.clamp(0.03, 1.0)), TEAL, 2.0);
            }
            arrow(canvas, view, TEAL, 0.86);
        }
        Mark::Done => {
            canvas.fill(arc(radius, 1.0), TEAL);
            arrow(canvas, view, INK, 1.0);
        }
        Mark::Failed => {
            canvas.fill(arc(radius, 1.0), ROSE);
            let d = 3.1;
            let mut cross = PathBuilder::new();
            cross.move_to(CENTRE - d, CENTRE - d);
            cross.line_to(CENTRE + d, CENTRE + d);
            cross.move_to(CENTRE + d, CENTRE - d);
            cross.line_to(CENTRE - d, CENTRE + d);
            canvas.line(cross.finish(), INK, 1.8);
        }
        Mark::Approval => {
            canvas.fill(arc(radius, 1.0), AMBER);
            let mut stem = PathBuilder::new();
            stem.move_to(CENTRE, CENTRE - 4.4);
            stem.line_to(CENTRE, CENTRE + 0.8);
            canvas.line(stem.finish(), INK, 2.0);
            canvas.fill(PathBuilder::from_circle(CENTRE, CENTRE + 4.3, 1.2), INK);
        }
    }
}

/// Up for sending, down for receiving, and both side by side.
fn arrow(canvas: &mut Canvas, view: &View, color: (u8, u8, u8, u8), scale: f32) {
    let mut path = PathBuilder::new();
    let mut one = |x: f32, up: f32, wing: f32| {
        let (length, y) = (4.2 * scale, CENTRE);
        path.move_to(x, y + length * up);
        path.line_to(x, y - length * up);
        path.move_to(x - wing, y - (length - wing) * up);
        path.line_to(x, y - length * up);
        path.line_to(x + wing, y - (length - wing) * up);
    };
    match (view.sending, view.receiving) {
        (true, true) => {
            one(CENTRE - 2.6 * scale, 1.0, 2.0 * scale);
            one(CENTRE + 2.6 * scale, -1.0, 2.0 * scale);
        }
        (true, false) => one(CENTRE, 1.0, 3.2 * scale),
        (false, _) => one(CENTRE, -1.0, 3.2 * scale),
    }
    let width = if view.sending && view.receiving {
        1.4
    } else {
        1.7
    };
    canvas.line(path.finish(), color, width);
}

/// Part of the circle around the icon's centre, clockwise from the top.
fn arc(radius: f32, part: f32) -> Option<Path> {
    if part >= 1.0 {
        return PathBuilder::from_circle(CENTRE, CENTRE, radius);
    }
    let steps = (64.0 * part).ceil().max(2.0) as u16;
    let mut path = PathBuilder::new();
    for step in 0..=steps {
        let turn = part * f32::from(step) / f32::from(steps) * std::f32::consts::TAU;
        let (sin, cos) = turn.sin_cos();
        let (x, y) = (CENTRE + radius * sin, CENTRE - radius * cos);
        if step == 0 {
            path.move_to(x, y);
        } else {
            path.line_to(x, y);
        }
    }
    path.finish()
}

fn text(canvas: &mut Canvas, text: &str, x: f32, baseline: f32, color: (u8, u8, u8, u8)) {
    let mut path = PathBuilder::new();
    let mut x = x;
    for (advance, outline) in text.chars().filter_map(glyph) {
        trace(&mut path, outline, x, baseline);
        x += advance * TEXT;
    }
    canvas.fill(path.finish(), color);
}

/// Adds an outline made of `M x y`, `L x y`, `Q x y x y` and `Z`.
fn trace(path: &mut PathBuilder, outline: &str, x: f32, baseline: f32) {
    let size = TEXT / 1000.0;
    let starts: Vec<_> = outline
        .char_indices()
        .filter(|(_, c)| c.is_ascii_uppercase())
        .map(|(at, _)| at)
        .chain([outline.len()])
        .collect();
    for pair in starts.windows(2) {
        let (Some(from), Some(to)) = (pair.first(), pair.last()) else {
            continue;
        };
        let (name, numbers) = outline[*from..*to].split_at(1);
        let numbers: Vec<f32> = numbers.split(' ').filter_map(|n| n.parse().ok()).collect();
        let at = |ax: f32, ay: f32| (x + ax * size, baseline - ay * size);
        match (name, numbers.as_slice()) {
            ("M", [ax, ay]) => {
                let (ax, ay) = at(*ax, *ay);
                path.move_to(ax, ay);
            }
            ("L", [ax, ay]) => {
                let (ax, ay) = at(*ax, *ay);
                path.line_to(ax, ay);
            }
            ("Q", [cx, cy, ax, ay]) => {
                let ((cx, cy), (ax, ay)) = (at(*cx, *cy), at(*ax, *ay));
                path.quad_to(cx, cy, ax, ay);
            }
            _ => path.close(),
        }
    }
}
