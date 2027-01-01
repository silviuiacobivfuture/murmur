//! Changes a picture or a page of a PDF: with a finger, a pen, a mouse, or the keys, which
//! move a cross.

use std::sync::Arc;

use eframe::egui::{
    Color32, Context, CursorIcon, Id, Key, Mesh, PointerButton, Pos2, Rect, Role, Sense, Shape,
    Stroke, Ui, Vec2, WidgetInfo, pos2, vec2,
};
use image::imageops::{self, FilterType};

use super::{
    draw,
    history::{MOST_STEPS, Steps},
    marks::{COLOURS, Mark, TOOLS, Tool, Value},
    picture::Shown,
    raster::{self, Letters},
    stage::Manner,
    zoom::{Fit, Zoom},
};
use crate::{
    icons,
    kit::{self, Button, Field},
    text,
    theme::{self, Palette},
};

/// The page has the same limit, since phones refuse larger ones.
const MOST_PIXELS: f32 = 16e6;
const KEY_STEP: f32 = 12.0;
const MOST_LETTERS: usize = 200;

const MANNER: Manner = Manner {
    role: Role::Canvas,
    ..Manner::plain("The picture. The arrow keys move the cross. Enter begins and ends a mark")
};

pub struct Paper {
    pub zoom: Zoom,
    base: Shown,
    /// Of the new file.
    pub name: String,
    steps: Steps<Value>,
    /// Lines are as wide on a small picture as on a large one.
    wide: f32,
    tool: Tool,
    colour: Color32,
    text: String,
    live: Option<Mark>,
    /// From the left top of what is seen, on the screen.
    cross: Option<Vec2>,
    /// Where the picture was in the last frame, and the stage.
    seen: (Rect, Rect),
    asks_text: bool,
}

fn field() -> Id {
    Id::unique(("field", "mark text"))
}

/// Takes a while for a large picture, so it is called beside the frame.
pub fn small_enough(ctx: &Context, shown: Shown) -> Shown {
    let size = shown.size();
    let by = (MOST_PIXELS / (size.x * size.y)).sqrt();
    if by >= 1.0 {
        return shown;
    }
    let size = (size * by).floor();
    let small = imageops::resize(
        &*shown.picture,
        size.x as u32,
        size.y as u32,
        FilterType::Triangle,
    );
    Shown::new(ctx, Arc::new(small))
}

impl Paper {
    pub fn new(base: Shown, name: String) -> Self {
        let size = base.size();
        let mut zoom = Zoom::new(Fit::Paper, vec![size]);
        zoom.stage.takes_keys = true;
        Self {
            zoom,
            name,
            steps: Steps::new(Value::default(), MOST_STEPS),
            wide: (size.max_elem() / 260.0).max(2.0),
            tool: Tool::Pen,
            colour: COLOURS[0].1,
            text: String::new(),
            live: None,
            cross: None,
            seen: (Rect::ZERO, Rect::ZERO),
            asks_text: false,
            base,
        }
    }

    pub fn is_changed(&self) -> bool {
        self.steps.is_changed()
    }

    pub fn can_undo(&self) -> bool {
        self.steps.can_undo() || self.live.is_some()
    }

    pub fn step(&mut self, is_back: bool) {
        if self.live.take().is_some() {
            return;
        }
        match is_back {
            true => self.steps.undo(),
            false => self.steps.redo(),
        };
    }

    /// All that is needed to make the new picture beside the frame.
    pub fn made(&self, ctx: &Context) -> (Shown, Value, Vec<Letters>) {
        let value = self.steps.now().clone();
        let letters = raster::letters(ctx, &value);
        (self.base.clone(), value, letters)
    }

    fn change(&mut self, change: impl FnOnce(&mut Value)) {
        let mut value = self.steps.now().clone();
        change(&mut value);
        self.steps.set(value, false);
    }

    fn scale(&self) -> f32 {
        self.seen.0.width() / self.steps.now().size(self.base.size()).x.max(1.0)
    }

    /// A place on the screen as one of the picture.
    fn place_at(&self, at: Pos2) -> Pos2 {
        let from = (at - self.seen.0.min) / self.scale().max(f32::EPSILON);
        self.steps.now().back(self.base.size(), from.to_pos2())
    }

    fn mark(&self, points: Vec<Pos2>) -> Mark {
        Mark {
            tool: self.tool,
            colour: self.colour,
            size: self.wide,
            points,
            text: match self.tool {
                Tool::Text => text::clean(&self.text),
                _ => String::new(),
            },
            turn: self.steps.now().turn,
        }
    }

    fn begin(&mut self, place: Pos2) {
        if self.tool != Tool::Text {
            self.live = Some(self.mark(vec![place, place]));
            return;
        }
        if self.text.trim().is_empty() {
            self.asks_text = true;
            return;
        }
        let mark = Arc::new(self.mark(vec![place]));
        self.change(|value| value.marks.push(mark));
    }

    fn go_on(&mut self, place: Pos2) {
        let Some(live) = &mut self.live else {
            return;
        };
        match live.tool {
            Tool::Pen if live.points.last() == Some(&place) => {}
            Tool::Pen => live.points.push(place),
            _ => live.points[1] = place,
        }
    }

    fn finish(&mut self) {
        let Some(mark) = self.live.take() else {
            return;
        };
        if mark.tool == Tool::Crop {
            if let Some(part) = self.steps.now().cut(self.base.size(), &mark) {
                self.change(|value| value.crop = Some(part));
            }
        } else if mark.is_meant() {
            self.change(|value| value.marks.push(Arc::new(mark)));
        }
    }

    /// Shows the cross, and returns its place in the picture.
    fn show_cross(&mut self, by: Vec2) -> Pos2 {
        let (paper, stage) = self.seen;
        let cross = self.cross.map_or(paper.size() / 2.0, |cross| cross + by);
        let cross = cross.clamp(Vec2::ZERO, paper.size());
        self.cross = Some(cross);
        let at = paper.min + cross;
        // What is outside of the stage is brought into it.
        let inside = at.clamp(stage.min + vec2(14.0, 14.0), stage.max - vec2(14.0, 14.0));
        if at != inside {
            self.zoom.stage.scroll_by(at - inside);
        }
        self.place_at(at)
    }

    /// Returns whether the key was used.
    pub fn key(&mut self, ui: &Ui, key: Key, has_shift: bool) -> bool {
        if !self.zoom.stage.has_keys(ui) {
            return false;
        }
        let by = match key {
            Key::ArrowDown => Vec2::DOWN,
            Key::ArrowUp => Vec2::UP,
            Key::ArrowRight => Vec2::RIGHT,
            Key::ArrowLeft => Vec2::LEFT,
            Key::Escape => return self.live.take().is_some(),
            Key::Enter | Key::Space if self.live.is_some() => {
                self.finish();
                return true;
            }
            Key::Enter | Key::Space => {
                let place = self.show_cross(Vec2::ZERO);
                self.begin(place);
                return true;
            }
            _ => return false,
        };
        let place = self.show_cross(by * if has_shift { 1.0 } else { KEY_STEP });
        self.go_on(place);
        true
    }

    pub fn show(&mut self, ui: &mut Ui) {
        self.zoom.resize(self.steps.now().size(self.base.size()));
        // A second finger makes the picture larger, and the first one drew nothing.
        let fingers = ui.input(|input| input.multi_touch().is_some());
        if fingers {
            self.live = None;
        }
        let mut zoom = std::mem::replace(&mut self.zoom, Zoom::new(Fit::Paper, Vec::new()));
        zoom.show(ui, MANNER, |ui, places, all| {
            let Some(place) = places.first() else {
                return;
            };
            self.seen = (*place, all);
            let response = ui.interact(*place, ui.scope_id().with("paper"), Sense::drag());
            response.widget_info(|| WidgetInfo::labeled(Role::Image, true, "The new picture"));
            let at = response.interact_pointer_pos().map(|at| self.place_at(at));
            if let Some(at) = at.filter(|_| !fingers) {
                if response.drag_started_by(PointerButton::Primary) {
                    self.cross = None;
                    self.begin(at);
                } else if response.dragged_by(PointerButton::Primary) && self.cross.is_none() {
                    self.go_on(at);
                }
            }
            if response.drag_stopped() && self.cross.is_none() {
                self.finish();
            }
            if response.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
            }
            self.paint(ui);
        });
        self.zoom = zoom;
        if self.asks_text {
            self.zoom.stage.takes_keys = false;
        }
    }

    fn paint(&self, ui: &Ui) {
        let (place, _) = self.seen;
        let (whole, value, scale) = (self.base.size(), self.steps.now(), self.scale());
        let painter = ui.painter();
        // The corners of what is seen show other parts of the picture once it is turned.
        let mut mesh = Mesh::with_texture(self.base.texture.id());
        let size = value.size(whole);
        for corner in [
            vec2(0.0, 0.0),
            vec2(1.0, 0.0),
            vec2(1.0, 1.0),
            vec2(0.0, 1.0),
        ] {
            let of = value.back(whole, (corner * size).to_pos2());
            mesh.vertices.push(eframe::egui::epaint::Vertex {
                pos: place.min + corner * place.size(),
                uv: pos2(of.x / whole.x, of.y / whole.y),
                color: Color32::WHITE,
            });
        }
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        painter.add(Shape::mesh(mesh));
        let inside = painter.with_clip_rect(place.intersect(painter.clip_rect()));
        let there = |at: Pos2| place.min + value.there(whole, at).to_vec2() * scale;
        for mark in value
            .marks
            .iter()
            .map(Arc::as_ref)
            .chain(self.live.as_ref())
        {
            draw::mark(&inside, mark, value.turn, scale, &there);
        }
        if let Some(cross) = self.cross {
            let at = place.min + cross;
            for (wide, color) in [(4.0, Color32::WHITE), (2.0, COLOURS[4].1)] {
                let reach = 11.0 + wide / 2.0;
                let stroke = Stroke::new(wide, color);
                painter.line_segment([at - vec2(reach, 0.0), at + vec2(reach, 0.0)], stroke);
                painter.line_segment([at - vec2(0.0, reach), at + vec2(0.0, reach)], stroke);
            }
        }
    }

    fn tools(&mut self, ui: &mut Ui) {
        if let Some(tool) = kit::segmented(ui, &TOOLS, Some(self.tool)) {
            (self.tool, self.live) = (tool, None);
        }
    }

    pub fn bar(&mut self, ui: &mut Ui) {
        let is_narrow = theme::is_narrow(ui.ctx());
        if is_narrow {
            ui.horizontal(|ui| self.tools(ui));
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 20.0;
            if !is_narrow {
                self.tools(ui);
            }
            let turn = Button::new("Turn").icon(icons::ARROWS_CLOCKWISE).small();
            if ui.add(turn.tip("Turn it to the right")).clicked() {
                self.live = None;
                self.change(|value| value.turn = (value.turn + 1) % 4);
            }
        });
        if self.tool == Tool::Text {
            let hint = "Your text, then press on the picture";
            let response = Field::new("mark text", hint).show(ui, &mut self.text);
            if response.changed() {
                self.text = text::start(&self.text, MOST_LETTERS).to_owned();
            }
            if std::mem::take(&mut self.asks_text) {
                response.request_focus();
            }
        }
        if self.tool == Tool::Crop {
            kit::note(ui, "Draw a frame around the part that stays.");
            return;
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            // The first one begins where the words do.
            ui.add_space(-8.0);
            for (name, colour) in COLOURS {
                if swatch(ui, name, colour, self.colour == colour) {
                    self.colour = colour;
                }
            }
        });
    }

    /// Whether the keys write in a field of its own.
    pub fn is_writing(ui: &Ui) -> bool {
        ui.memory(|memory| memory.has_focus(field()))
    }
}

fn swatch(ui: &mut Ui, name: &str, colour: Color32, is_chosen: bool) -> bool {
    let p = Palette::of(ui);
    let side = theme::pressable(ui, 40.0);
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(side), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, is_chosen, name));
    let painter = ui.painter();
    if is_chosen {
        painter.circle_stroke(rect.center(), 16.0, Stroke::new(2.0, p.text));
    }
    painter.circle(rect.center(), 12.0, colour, Stroke::new(1.0, p.border));
    kit::focus_ring(ui, &response, theme::RADIUS);
    response.on_hover_text(name).clicked()
}
