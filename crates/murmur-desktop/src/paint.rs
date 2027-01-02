//! Paths and colours on a picture in memory, for the badge and the cards.

use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap, Stroke, Transform,
};

/// Red, green, blue and alpha.
pub(crate) type Ink = (u8, u8, u8, u8);
/// Left, top, width and height, in points.
pub(crate) type Area = (f32, f32, f32, f32);

pub(crate) struct Canvas {
    pub pixmap: Pixmap,
    scale: f32,
}

fn paint((r, g, b, a): Ink) -> Paint<'static> {
    let mut paint = Paint {
        anti_alias: true,
        ..Paint::default()
    };
    paint.set_color(Color::from_rgba8(r, g, b, a));
    paint
}

impl Canvas {
    /// The size is in pixels. Returns `None` only if there is no memory for it.
    pub fn new((width, height): (u16, u16), scale: f32) -> Option<Self> {
        let pixmap = Pixmap::new(width.into(), height.into())?;
        Some(Self { pixmap, scale })
    }

    pub fn fill(&mut self, path: Option<Path>, color: Ink) {
        let scale = Transform::from_scale(self.scale, self.scale);
        if let Some(path) = path {
            self.pixmap
                .fill_path(&path, &paint(color), FillRule::Winding, scale, None);
        }
    }

    pub fn line(&mut self, path: Option<Path>, color: Ink, width: f32) {
        let scale = Transform::from_scale(self.scale, self.scale);
        let stroke = Stroke {
            width,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };
        if let Some(path) = path {
            self.pixmap
                .stroke_path(&path, &paint(color), &stroke, scale, None);
        }
    }
}

/// Distance of the control points that make a cubic curve a quarter circle.
const KAPPA: f32 = 0.552_285;

/// A rectangle with round corners.
pub(crate) fn rounded((x, y, width, height): Area, radius: f32) -> Option<Path> {
    let r = radius.min(width / 2.0).min(height / 2.0).max(0.0);
    let k = r * KAPPA;
    let (left, right) = (x + r, x + width - r);
    let (top, bottom) = (y + r, y + height - r);
    let (end, foot) = (x + width, y + height);
    let mut path = PathBuilder::new();
    path.move_to(left, y);
    path.line_to(right, y);
    path.cubic_to(right + k, y, end, top - k, end, top);
    path.line_to(end, bottom);
    path.cubic_to(end, bottom + k, right + k, foot, right, foot);
    path.line_to(left, foot);
    path.cubic_to(left - k, foot, x, bottom + k, x, bottom);
    path.line_to(x, top);
    path.cubic_to(x, top - k, left - k, y, left, y);
    path.close();
    path.finish()
}
