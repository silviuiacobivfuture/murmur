//! The lines between agents that talk, and the dot that runs along one when its message
//! comes. It moves only then, and not where the system asks for less motion.

use eframe::egui::{Rect, Shape, Stroke, Ui, vec2};
use murmur_core::Address;

use super::{
    facts::{Heard, Pair, Talk, pair},
    layout,
};
use crate::{
    text,
    theme::Palette,
};

/// How long a dot is on its way, in seconds.
const LASTS: f64 = 1.1;
/// A message that is older has no dot any more, in milliseconds.
const NEW: u64 = 60_000;

#[derive(Default)]
pub struct Ways {
    /// The room that was listened to, and its last messages.
    room: Option<String>,
    heard: Heard,
    /// Which lines have a dot now, and since when.
    dots: Vec<(Pair, f64)>,
}

impl Ways {
    pub fn show(
        &mut self,
        ui: &Ui,
        (room, is_loaded, is_still): (&str, bool, bool),
        talks: &[Talk],
        place_of: impl Fn(&Address) -> Option<Rect>,
    ) {
        let now = ui.input(|input| input.time);
        self.listen((room, is_loaded, is_still), talks, now);
        let p = Palette::of(ui);
        let painter = ui.painter();
        for (lane, talk) in talks.iter().enumerate() {
            let Some((from, to)) = place_of(&talk.from).zip(place_of(&talk.to)) else {
                continue;
            };
            let points = layout::rounded(&layout::way(from, to, lane));
            let Some(end) = points.last().copied() else {
                continue;
            };
            let color = if talk.waits { p.warn } else { p.faint };
            let stroke = Stroke::new(1.75, color);
            if !ui.is_rect_visible(Rect::from_points(&points).expand(8.0)) {
                continue;
            }
            let dot = self.dots.iter().find(|(of, _)| *of == pair(talk));
            let share = dot.map(|(_, since)| ((now - since) / LASTS) as f32);
            let dot = share.and_then(|share| layout::along(&points, eased(share)));
            match talk.waits {
                true => painter.extend(Shape::dashed_line(&points, stroke, 5.0, 4.0)),
                false => {
                    painter.add(Shape::line(points, stroke));
                }
            }
            let tip = [vec2(-7.0, -4.5), vec2(1.0, 0.0), vec2(-7.0, 4.5)];
            let tip = tip.map(|by| end + by).to_vec();
            painter.add(Shape::convex_polygon(tip, color, Stroke::NONE));
            if let Some(dot) = dot {
                painter.circle(dot, 5.0, p.agent, Stroke::new(2.0, p.page));
            }
        }
        if !self.dots.is_empty() {
            ui.ctx().request_repaint();
        }
    }

    /// Notices new messages. The first look at a room shows none as new.
    fn listen(
        &mut self,
        (room, is_loaded, is_still): (&str, bool, bool),
        talks: &[Talk],
        now: f64,
    ) {
        self.dots.retain(|(_, since)| now - since < LASTS);
        if !is_loaded {
            self.room = None;
            return;
        }
        let is_known = self.room.as_deref() == Some(room);
        let heard: Heard = talks.iter().map(|talk| (pair(talk), talk.id)).collect();
        if is_known && !is_still {
            let clock = text::now();
            for talk in talks {
                let of = pair(talk);
                let is_new = self.heard.get(&of) != Some(&talk.id);
                if is_new && clock.saturating_sub(talk.at) < NEW {
                    self.dots.retain(|(other, _)| *other != of);
                    self.dots.push((of, now));
                }
            }
        }
        if !is_known {
            self.room = Some(room.to_owned());
            self.dots.clear();
        }
        self.heard = heard;
    }
}

/// Slow at both ends.
fn eased(share: f32) -> f32 {
    match share < 0.5 {
        true => 2.0 * share * share,
        false => 1.0 - 2.0 * (1.0 - share).powi(2),
    }
}
