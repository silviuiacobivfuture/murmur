//! What is around the views when the window floats without a title bar: a strip
//! to move it by with a button to close it, round corners, an edge and a shadow.
//!
//! No view knows of it. They get less room, and what they paint is fitted to the
//! corners afterwards.

use eframe::egui::{
    self, Color32, CornerRadius, CursorIcon, FullOutput, Id, PointerButton, RawInput, Rect,
    ResizeDirection, SafeAreaInsets, Sense, Shadow, Shape, Stroke, StrokeKind, Ui, UiBuilder,
    ViewportCommand, WidgetInfo,
    accesskit::Role,
    epaint::{ClippedShape, MarginF32},
    pos2, vec2,
};

use crate::{
    icons,
    theme::{self, Palette},
};

/// Added above the views, which have an empty edge of their own there.
const STRIP: f32 = 18.0;
/// The window can be moved by this much at its top.
const HANDLE: f32 = 30.0;
const CLOSE: f32 = 24.0;
/// Room for the shadow. The window can be resized from there too.
#[cfg(any(test, target_os = "linux"))]
pub const SHADE: f32 = 32.0;
/// How far inside its edge the window can be resized.
const GRIP: f32 = 5.0;
const CORNER: f32 = 14.0;
/// More than rounding to pixels moves an edge.
const NEAR: f32 = 1.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Chrome {
    strip: f32,
    /// Transparent space around the window, in points.
    pub shade: f32,
    radius: u8,
    has_edge: bool,
    /// The system does not do it for a window without a title bar.
    has_grips: bool,
}

/// What the Human does with the window itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    Close,
    /// The system moves or resizes it now, and keeps the end of the press for
    /// itself.
    Drag,
}

/// Lets go of the button that the system took over, or else the next press
/// would not count as one.
pub fn let_go(ctx: &egui::Context, input: &mut RawInput) {
    let released = egui::Event::PointerButton {
        pos: ctx.pointer_latest_pos().unwrap_or_default(),
        button: PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    };
    input.events.insert(0, released);
}

impl Chrome {
    /// The system draws corners, edge and shadow.
    pub fn by_system(has_grips: bool) -> Self {
        Self {
            strip: STRIP,
            has_grips,
            ..Self::default()
        }
    }

    /// murmur draws them, which needs a desktop that can show transparency.
    #[cfg(any(test, target_os = "linux"))]
    pub fn drawn(is_transparent: bool) -> Self {
        Self {
            shade: if is_transparent { SHADE } else { 0.0 },
            radius: if is_transparent { 12 } else { 0 },
            has_edge: true,
            ..Self::by_system(true)
        }
    }

    pub fn is_floating(&self) -> bool {
        self.strip > 0.0
    }

    /// Leaves the views the room inside. A window that fills the screen has
    /// neither shadow nor corners.
    pub fn fit(&mut self, input: &mut RawInput, whole: Self) {
        let viewport = input.viewport();
        let fills = viewport.maximized == Some(true) || viewport.fullscreen == Some(true);
        *self = whole;
        if fills && whole.is_floating() {
            *self = Self {
                strip: whole.strip,
                ..Self::default()
            };
        }
        if self.is_floating() {
            input.safe_area_insets = Some(SafeAreaInsets(self.insets()));
        }
    }

    fn insets(&self) -> MarginF32 {
        let mut insets = MarginF32::same(self.shade);
        insets.top += self.strip;
        insets
    }

    /// Shows the views, and everything around them.
    pub fn show(&self, ui: &mut Ui, views: impl FnOnce(&mut Ui)) -> Option<Asked> {
        if !self.is_floating() {
            views(ui);
            return None;
        }
        let frame = ui.ctx().viewport_rect().shrink(self.shade);
        let dark = ui.visuals().dark_mode;
        if self.shade > 0.0 {
            let shadow = Shadow {
                offset: [0, 8],
                blur: 40,
                spread: 0,
                color: Color32::from_black_alpha(if dark { 170 } else { 80 }),
            };
            ui.painter().add(shadow.as_shape(frame, self.radius));
        }
        let page = Palette::of(ui).page;
        ui.painter().rect_filled(frame, self.radius, page);
        let inside = ui.ctx().content_rect();
        views(&mut ui.new_child(UiBuilder::new().max_rect(inside)));
        if self.has_edge {
            let edge = match dark {
                true => Color32::from_white_alpha(44),
                false => Color32::from_black_alpha(45),
            };
            let edge = Stroke::new(1.0, edge);
            let painter = ui.painter();
            painter.rect_stroke(frame, self.radius, edge, StrokeKind::Inside);
        }
        let asked = strip(ui, frame);
        let is_resized = self.has_grips && self.grips(ui, frame);
        asked.or(is_resized.then_some(Asked::Drag))
    }

    /// True if one is pressed.
    fn grips(&self, ui: &Ui, frame: Rect) -> bool {
        let pressed = ui.input(|input| input.pointer.button_pressed(PointerButton::Primary));
        let mut hit = None;
        for (name, direction, cursor, rect) in grips(frame, self.shade) {
            // What is below gets no click then.
            let grip = ui.interact(rect, Id::unique(("grip", name)), Sense::drag());
            if grip.contains_pointer() {
                hit = Some((direction, cursor));
            }
        }
        let Some((direction, cursor)) = hit else {
            return false;
        };
        ui.ctx().set_cursor_icon(cursor);
        if pressed {
            let resize = ViewportCommand::BeginResize(direction);
            ui.ctx().send_viewport_cmd(resize);
        }
        pressed
    }

    /// Lets everything that fills the views to their edges fill the strip and
    /// the corners too, whichever views there are.
    pub fn trim(&self, output: &mut FullOutput, viewport: Rect) {
        if !self.is_floating() {
            return;
        }
        let inside = viewport - self.insets();
        let frame = viewport.shrink(self.shade);
        for ClippedShape {
            clip_rect, shape, ..
        } in &mut output.shapes
        {
            if is_near(clip_rect.top(), inside.top()) {
                clip_rect.min.y = frame.top();
            }
            self.trim_shape(shape, inside, frame);
        }
    }

    fn trim_shape(&self, shape: &mut Shape, inside: Rect, frame: Rect) {
        match shape {
            Shape::Vec(shapes) => {
                for shape in shapes {
                    self.trim_shape(shape, inside, frame);
                }
            }
            Shape::Rect(filled) => {
                let rect = &mut filled.rect;
                // What is low is a button or a tab, and stays below the strip.
                if is_near(rect.top(), inside.top()) && rect.height() > 2.0 * STRIP {
                    rect.min.y = frame.top();
                }
                let at = |x: bool, y: bool| if x && y { self.radius } else { 0 };
                let (left, right) = (
                    is_near(rect.left(), frame.left()),
                    is_near(rect.right(), frame.right()),
                );
                let (top, bottom) = (
                    is_near(rect.top(), frame.top()),
                    is_near(rect.bottom(), frame.bottom()),
                );
                let old = filled.corner_radius;
                filled.corner_radius = CornerRadius {
                    nw: old.nw.max(at(left, top)),
                    ne: old.ne.max(at(right, top)),
                    sw: old.sw.max(at(left, bottom)),
                    se: old.se.max(at(right, bottom)),
                };
            }
            _ => {}
        }
    }
}

fn is_near(a: f32, b: f32) -> bool {
    (a - b).abs() < NEAR
}

/// Moves the window, and closes it.
fn strip(ui: &mut Ui, frame: Rect) -> Option<Asked> {
    let space = (HANDLE - CLOSE) / 2.0 + 1.0;
    let corner = pos2(frame.right() - CLOSE - space - 2.0, frame.top() + space);
    let rect = Rect::from_min_size(corner, vec2(CLOSE, CLOSE));
    // Up to the button, since a press there would move the window as well.
    let bar = Rect::from_min_max(frame.min, pos2(rect.left(), frame.top() + HANDLE));
    let bar = ui.interact(bar, Id::unique("move the window"), Sense::drag());
    let is_moved = bar.drag_started_by(PointerButton::Primary);
    if is_moved {
        ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
    }
    let close = ui.interact(rect, Id::unique("close the window"), Sense::click());
    const NAME: &str = "Close the window (Escape)";
    close.widget_info(|| WidgetInfo::labeled(Role::Button, true, NAME));
    let p = Palette::of(ui);
    let is_marked = close.hovered() || close.has_focus();
    if is_marked {
        ui.painter().rect_filled(rect, 7.0, p.raised);
    }
    if close.has_focus() {
        let line = Stroke::new(1.5, p.accent);
        ui.painter()
            .rect_stroke(rect, 7.0, line, StrokeKind::Inside);
    }
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        icons::X,
        theme::icon(theme::ICON_SMALL),
        if is_marked { p.text } else { p.soft },
    );
    match crate::kit::tip(close, NAME).clicked() {
        true => Some(Asked::Close),
        false => is_moved.then_some(Asked::Drag),
    }
}

type Grip = (&'static str, ResizeDirection, CursorIcon, Rect);

/// The corners come last, since what is asked for last wins.
fn grips(frame: Rect, shade: f32) -> [Grip; 8] {
    let (out, inner) = (frame.expand(shade), frame.shrink(GRIP));
    let part = |x: [f32; 2], y: [f32; 2]| Rect::from_x_y_ranges(x[0]..=x[1], y[0]..=y[1]);
    let (across, down) = ([out.left(), out.right()], [out.top(), out.bottom()]);
    let (west, east) = ([out.left(), inner.left()], [inner.right(), out.right()]);
    let (north, south) = ([out.top(), inner.top()], [inner.bottom(), out.bottom()]);
    // A corner is easier to hit than the end of an edge.
    let near = |side: [f32; 2], is_first: bool| match is_first {
        true => [side[0], side[1] + CORNER - GRIP],
        false => [side[0] - CORNER + GRIP, side[1]],
    };
    let (left, right) = (near(west, true), near(east, false));
    let (top, bottom) = (near(north, true), near(south, false));
    use CursorIcon as Cursor;
    use ResizeDirection as Way;
    [
        ("n", Way::North, Cursor::ResizeNorth, part(across, north)),
        ("s", Way::South, Cursor::ResizeSouth, part(across, south)),
        ("w", Way::West, Cursor::ResizeWest, part(west, down)),
        ("e", Way::East, Cursor::ResizeEast, part(east, down)),
        (
            "nw",
            Way::NorthWest,
            Cursor::ResizeNorthWest,
            part(left, top),
        ),
        (
            "ne",
            Way::NorthEast,
            Cursor::ResizeNorthEast,
            part(right, north),
        ),
        (
            "sw",
            Way::SouthWest,
            Cursor::ResizeSouthWest,
            part(left, bottom),
        ),
        (
            "se",
            Way::SouthEast,
            Cursor::ResizeSouthEast,
            part(right, bottom),
        ),
    ]
}

#[cfg(test)]
mod tests;
