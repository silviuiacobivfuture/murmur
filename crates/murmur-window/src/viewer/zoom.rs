//! Makes what is in a stage larger and smaller: with the buttons, the keys + and -, the
//! wheel with Ctrl, two fingers and a double press.

use eframe::egui::{Pos2, Rect, Sense, Ui, Vec2, pos2, vec2};

use super::stage::{Manner, Stage};

const LARGEST: f32 = 8.0;
const STEP: f32 = 1.25;

/// At which size all can be seen well.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Fit {
    /// A picture as a whole, and never larger than it is.
    Picture,
    /// Pages below each other, as wide as there is room.
    Pages,
    /// The same as a picture, with a little room around it to begin a mark.
    Paper,
}

pub struct Zoom {
    pub stage: Stage,
    fit: Fit,
    /// What is in it, one below the other, at the scale 1.
    parts: Vec<Vec2>,
    /// The scale that the Human chose.
    chosen: Option<f32>,
}

impl Zoom {
    pub fn new(fit: Fit, parts: Vec<Vec2>) -> Self {
        Self {
            stage: Stage::new(),
            fit,
            parts,
            chosen: None,
        }
    }

    /// It was turned or cut.
    pub fn resize(&mut self, part: Vec2) {
        if self.parts != [part] {
            self.parts = vec![part];
        }
    }

    fn fitting(&self) -> f32 {
        let widest = self.parts.iter().map(|part| part.x).fold(1.0, f32::max);
        let highest = self.parts.iter().map(|part| part.y).fold(1.0, f32::max);
        let room = self.stage.room;
        let whole = |room: Vec2| (room.x / widest).min(room.y / highest).min(1.0);
        let scale = match self.fit {
            Fit::Picture => whole(room),
            Fit::Pages => (room.x - 32.0).min(960.0) / widest,
            Fit::Paper => whole(room - Vec2::splat(24.0)),
        };
        scale.max(0.01)
    }

    pub fn now(&self) -> f32 {
        self.chosen.unwrap_or_else(|| self.fitting())
    }

    pub fn words(&self) -> String {
        format!("{}%", (self.now() * 100.0).round())
    }

    /// Each part at a scale, and the size of all of them with the space around them.
    fn places(&self, scale: f32) -> (Vec<Rect>, Vec2) {
        let gap = if self.fit == Fit::Pages { 16.0 } else { 0.0 };
        let sizes = self
            .parts
            .iter()
            .map(|part| (*part * scale).max(Vec2::splat(1.0)));
        let sizes: Vec<_> = sizes.collect();
        let widest = sizes.iter().map(|size| size.x).fold(0.0, f32::max);
        let mut top = gap;
        let places = sizes.iter().map(|size| {
            let place = Rect::from_min_size(pos2((widest - size.x) / 2.0, top), *size);
            top += size.y + gap;
            place
        });
        let places = places.collect();
        (places, vec2(widest, top))
    }

    /// The space before it, if there is more room than it needs.
    fn margin(&self, size: Vec2) -> Vec2 {
        ((self.stage.room - size) / 2.0).max(Vec2::ZERO)
    }

    /// What is at `at`, from the left top of the stage, stays there.
    fn set(&mut self, next: Option<f32>, at: Option<Vec2>) {
        let at = at.unwrap_or(self.stage.room / 2.0);
        let (_, old) = self.places(self.now());
        let share = (self.stage.place() + at - self.margin(old)) / old.max(Vec2::splat(1.0));
        let least = (self.fitting() / 2.0).min(0.25);
        self.chosen = next.map(|next| next.max(least).min(LARGEST));
        let (_, new) = self.places(self.now());
        let place = share * new + self.margin(new) - at;
        self.stage.go_to(place, new.max(self.stage.room));
    }

    pub fn larger(&mut self) {
        self.set(Some(self.now() * STEP), None);
    }

    pub fn smaller(&mut self) {
        self.set(Some(self.now() / STEP), None);
    }

    pub fn all(&mut self) {
        self.set(None, None);
    }

    fn is_fitting(&self) -> bool {
        self.chosen
            .is_none_or(|chosen| (chosen / self.fitting() - 1.0).abs() < 0.01)
    }

    /// The contents get the places of the parts on the screen, and the part of the
    /// screen that can be seen. They are drawn above what takes a double press.
    pub fn show<R>(
        &mut self,
        ui: &mut Ui,
        manner: Manner,
        contents: impl FnOnce(&mut Ui, &[Rect], Rect) -> R,
    ) -> R {
        let all = ui.available_rect_before_wrap();
        self.stage.room = all.size();
        let pointer = ui.input(|input| input.pointer.latest_pos());
        if let Some(at) = pointer.filter(|at| all.contains(*at)) {
            let (by, moved) = ui.input(|input| {
                let touch = input.multi_touch();
                (
                    input.zoom_delta(),
                    touch.map(|touch| touch.translation_delta),
                )
            });
            if let Some(moved) = moved {
                self.stage.scroll_by(-moved);
            }
            if by != 1.0 {
                self.set(Some(self.now() * by), Some(at - all.min));
            }
        }
        let (places, size) = self.places(self.now());
        let margin = self.margin(size);
        let whole = size.max(self.stage.room.floor());
        let id = self.stage.id.with("inside");
        let (shown, pressed) = self.stage.show(ui, manner, |ui, _| {
            let (rect, _) = ui.allocate_exact_size(whole, Sense::hover());
            let origin = rect.min.to_vec2() + margin;
            let places: Vec<_> = places.iter().map(|place| place.translate(origin)).collect();
            let pressed = ui.interact(rect, id, Sense::click());
            let at: Option<Pos2> = pressed
                .double_clicked()
                .then(|| pressed.interact_pointer_pos())
                .flatten();
            (contents(ui, &places, all), (pressed.clicked(), at))
        });
        if pressed.0 {
            self.stage.takes_keys = true;
        }
        if let Some(at) = pressed.1 {
            let next = self.is_fitting().then(|| (self.fitting() * 2.5).max(1.0));
            self.set(next, Some(at - all.min));
            ui.ctx().request_repaint();
        }
        shown
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zoom(fit: Fit, part: Vec2) -> Zoom {
        let mut zoom = Zoom::new(fit, vec![part]);
        zoom.stage.room = vec2(400.0, 300.0);
        zoom
    }

    #[test]
    fn a_picture_fits_and_is_never_made_larger_by_itself() {
        assert_eq!(zoom(Fit::Picture, vec2(800.0, 300.0)).now(), 0.5);
        assert_eq!(zoom(Fit::Picture, vec2(20.0, 20.0)).now(), 1.0);
        assert_eq!(zoom(Fit::Pages, vec2(736.0, 900.0)).now(), 0.5);
    }

    #[test]
    fn what_is_under_the_pointer_stays_there() {
        let mut zoom = zoom(Fit::Picture, vec2(800.0, 600.0));
        // A quarter from the left and the top.
        zoom.set(Some(1.0), Some(vec2(100.0, 75.0)));
        assert_eq!(zoom.stage.place(), vec2(100.0, 75.0));
        zoom.set(Some(2.0), Some(vec2(100.0, 75.0)));
        assert_eq!(zoom.stage.place(), vec2(300.0, 225.0));
        zoom.all();
        assert_eq!(
            (zoom.words().as_str(), zoom.stage.place()),
            ("50%", Vec2::ZERO)
        );
    }

    #[test]
    fn there_is_a_largest_and_a_smallest_size() {
        let mut zoom = zoom(Fit::Picture, vec2(800.0, 600.0));
        (0..30).for_each(|_| zoom.larger());
        assert_eq!(zoom.words(), "800%");
        (0..60).for_each(|_| zoom.smaller());
        assert_eq!(zoom.words(), "25%");
    }
}
