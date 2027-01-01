//! Draws a mark on the sheet. `raster` puts the same one into the new picture.

use eframe::egui::{
    Align2, Color32, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2, emath::Rot2,
    epaint::TextShape, pos2,
};

use super::marks::{Mark, Tool};
use crate::theme;

/// `turn` is that of the picture now, and `there` leads from a place of it to the screen.
pub fn mark(painter: &Painter, mark: &Mark, turn: u8, scale: f32, there: &impl Fn(Pos2) -> Pos2) {
    let wide = mark.size * scale;
    let stroke = Stroke::new(wide, mark.colour);
    let (from, to) = mark.ends();
    let round = |at: Pos2| painter.circle_filled(at, wide / 2.0, mark.colour);
    match mark.tool {
        Tool::Pen => {
            painter.line(mark.points.iter().map(|at| there(*at)).collect(), stroke);
            round(there(from));
            round(there(to));
        }
        Tool::Box => {
            let area = Rect::from_two_pos(there(from), there(to));
            painter.rect_stroke(area, wide / 2.0, stroke, StrokeKind::Middle);
        }
        Tool::Arrow => {
            let (end, head) = mark.arrow();
            painter.line_segment([there(from), there(end)], stroke);
            round(there(from));
            let head = head.map(there).to_vec();
            painter.add(Shape::convex_polygon(head, mark.colour, Stroke::NONE));
        }
        Tool::Text => {
            let font = theme::bold((mark.size * 7.0 * scale).max(1.0));
            let galley = painter.layout_no_wrap(mark.text.clone(), font, mark.colour);
            let quarter = (f32::from(turn) - f32::from(mark.turn)) * std::f32::consts::FRAC_PI_2;
            let corner = Align2::LEFT_CENTER
                .anchor_size(Pos2::ZERO, galley.size())
                .min;
            let corner = Rot2::from_angle(quarter) * corner.to_vec2();
            let write = |by: Vec2, colour: Color32| {
                let at = there(from) + corner + by;
                let mut shape = TextShape::new(at, galley.clone(), colour);
                (shape.angle, shape.override_text_color) = (quarter, Some(colour));
                painter.add(shape);
            };
            // A light line around it, so that it can be read on everything.
            for side in 0..12 {
                let way = Vec2::angled(side as f32 * std::f32::consts::TAU / 12.0);
                write(way * wide * 0.7, Color32::WHITE);
            }
            write(Vec2::ZERO, mark.colour);
        }
        Tool::Crop => {
            let (all, part) = (
                painter.clip_rect(),
                Rect::from_two_pos(there(from), there(to)),
            );
            let dark = Color32::from_black_alpha(140);
            let part = part.intersect(all);
            for beside in [
                Rect::from_min_max(all.min, pos2(all.right(), part.top())),
                Rect::from_min_max(pos2(all.left(), part.bottom()), all.max),
                Rect::from_min_max(pos2(all.left(), part.top()), part.left_bottom()),
                Rect::from_min_max(part.right_top(), pos2(all.right(), part.bottom())),
            ] {
                painter.rect_filled(beside, 0.0, dark);
            }
            let light = Stroke::new(2.0, Color32::WHITE);
            painter.rect_stroke(part, 0.0, light, StrokeKind::Inside);
        }
    }
}
