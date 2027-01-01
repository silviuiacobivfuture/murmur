//! The marks of the Human on a picture. All places are those of the picture as it came,
//! so it can be turned and cut at any time.

use std::sync::Arc;

use eframe::egui::{Color32, Pos2, Rect, Vec2, pos2, vec2};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    Pen,
    Arrow,
    Box,
    Text,
    Crop,
}

pub const TOOLS: [(Tool, &str); 5] = [
    (Tool::Pen, "Pen"),
    (Tool::Arrow, "Arrow"),
    (Tool::Box, "Box"),
    (Tool::Text, "Text"),
    (Tool::Crop, "Crop"),
];

pub const COLOURS: [(&str, Color32); 5] = [
    ("Red", Color32::from_rgb(0xe0, 0x32, 0x2f)),
    ("Yellow", Color32::from_rgb(0xf2, 0xb7, 0x05)),
    ("Green", Color32::from_rgb(0x1f, 0x9d, 0x55)),
    ("Blue", Color32::from_rgb(0x2b, 0x6e, 0xf2)),
    ("Black", Color32::from_rgb(0x16, 0x18, 0x1d)),
];

#[derive(Clone, PartialEq, Debug)]
pub struct Mark {
    pub tool: Tool,
    pub colour: Color32,
    /// How wide its lines are, in pixels of the picture.
    pub size: f32,
    pub points: Vec<Pos2>,
    pub text: String,
    /// How the picture was turned, so that a text is upright.
    pub turn: u8,
}

impl Mark {
    pub fn ends(&self) -> (Pos2, Pos2) {
        let first = self.points.first().copied().unwrap_or_default();
        (first, self.points.last().copied().unwrap_or(first))
    }

    /// The place between both ends.
    pub fn area(&self) -> Rect {
        let (from, to) = self.ends();
        Rect::from_two_pos(from, to)
    }

    /// Where the line of an arrow ends, and its head.
    pub fn arrow(&self) -> (Pos2, [Pos2; 3]) {
        let (from, to) = self.ends();
        let far = from.distance(to);
        let head = (self.size * 5.0).min(far);
        let angle = (to - from).angle();
        let back = |by: f32, far: f32| to - Vec2::angled(angle + by) * far;
        (
            back(0.0, head * 0.8),
            [to, back(-0.45, head), back(0.45, head)],
        )
    }

    /// Whether it is long enough to be meant.
    pub fn is_meant(&self) -> bool {
        let (from, _) = self.ends();
        let mut points = self.points.iter();
        self.tool == Tool::Pen || points.any(|point| point.distance(from) > self.size * 2.0)
    }
}

/// All that was changed.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Value {
    /// Quarter turns to the right.
    pub turn: u8,
    /// The part that stays, in whole pixels.
    pub crop: Option<Rect>,
    pub marks: Vec<Arc<Mark>>,
}

impl Value {
    pub fn area(&self, whole: Vec2) -> Rect {
        self.crop
            .unwrap_or_else(|| Rect::from_min_size(Pos2::ZERO, whole))
    }

    /// How wide and high it is now.
    pub fn size(&self, whole: Vec2) -> Vec2 {
        let size = self.area(whole).size();
        match self.turn % 2 {
            0 => size,
            _ => size.yx(),
        }
    }

    /// From a place of the picture to one of what is seen, from its left top.
    pub fn there(&self, whole: Vec2, place: Pos2) -> Pos2 {
        let area = self.area(whole);
        match self.turn {
            0 => pos2(place.x - area.left(), place.y - area.top()),
            1 => pos2(area.bottom() - place.y, place.x - area.left()),
            2 => pos2(area.right() - place.x, area.bottom() - place.y),
            _ => pos2(place.y - area.top(), area.right() - place.x),
        }
    }

    /// And back.
    pub fn back(&self, whole: Vec2, place: Pos2) -> Pos2 {
        let area = self.area(whole);
        match self.turn {
            0 => pos2(area.left() + place.x, area.top() + place.y),
            1 => pos2(area.left() + place.y, area.bottom() - place.x),
            2 => pos2(area.right() - place.x, area.bottom() - place.y),
            _ => pos2(area.right() - place.y, area.top() + place.x),
        }
    }

    /// The part of a crop that is in the picture, or nothing if it is too small to be meant.
    pub fn cut(&self, whole: Vec2, mark: &Mark) -> Option<Rect> {
        let wanted = mark.area();
        let wanted = Rect::from_min_max(wanted.min.round(), wanted.max.round());
        let part = wanted.intersect(self.area(whole));
        let least = vec2(8.0, 8.0);
        (part.width() >= least.x && part.height() >= least.y).then_some(part)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mark(tool: Tool, points: &[(f32, f32)]) -> Mark {
        Mark {
            tool,
            colour: COLOURS[0].1,
            size: 2.0,
            points: points.iter().map(|(x, y)| pos2(*x, *y)).collect(),
            text: String::new(),
            turn: 0,
        }
    }

    #[test]
    fn a_place_goes_there_and_back_however_it_is_turned() {
        let whole = vec2(100.0, 60.0);
        let crop = Some(Rect::from_min_max(pos2(10.0, 20.0), pos2(90.0, 50.0)));
        for (turn, corner) in [
            (0, (0.0, 0.0)),
            (1, (30.0, 0.0)),
            (2, (80.0, 30.0)),
            (3, (0.0, 80.0)),
        ] {
            let value = Value {
                turn,
                crop,
                marks: Vec::new(),
            };
            let there = value.there(whole, pos2(10.0, 20.0));
            assert_eq!((there.x, there.y), corner, "{turn}");
            assert_eq!(value.back(whole, there), pos2(10.0, 20.0));
            let size = value.size(whole);
            assert!(there.x <= size.x && there.y <= size.y);
        }
    }

    #[test]
    fn a_crop_stays_in_the_picture_and_is_never_tiny() {
        let (value, whole) = (Value::default(), vec2(100.0, 60.0));
        let cut = |points| value.cut(whole, &mark(Tool::Crop, points));
        let part = Rect::from_min_max(pos2(0.0, 10.0), pos2(50.0, 60.0));
        assert_eq!(cut(&[(50.2, 10.0), (-20.0, 90.0)]), Some(part));
        assert_eq!(cut(&[(1.0, 1.0), (5.0, 50.0)]), None);
        assert_eq!(cut(&[(200.0, 200.0), (300.0, 300.0)]), None);
    }

    #[test]
    fn a_press_without_a_way_is_a_mark_of_the_pen_only() {
        let points = [(5.0, 5.0), (6.0, 5.0)];
        assert!(mark(Tool::Pen, &points).is_meant());
        assert!(!mark(Tool::Arrow, &points).is_meant());
        assert!(mark(Tool::Box, &[(5.0, 5.0), (15.0, 5.0)]).is_meant());
    }
}
