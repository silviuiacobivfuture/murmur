//! The part of the sheet that the file is in. It scrolls, and can have the keys.

use std::sync::atomic::{AtomicU64, Ordering};

use eframe::egui::{
    Event, EventFilter, Id, Key, Rect, Role, ScrollArea, Sense, Stroke, StrokeKind, Ui, UiBuilder,
    Vec2, WidgetInfo,
    containers::scroll_area::{DragScroll, ScrollSource},
    vec2,
};

use crate::theme::Palette;

/// Each has an ID of its own, so that the next file never begins where this one was.
static STAGES: AtomicU64 = AtomicU64::new(0);

/// How far one press of an arrow goes.
const LINE: f32 = 60.0;

pub struct Stage {
    pub id: Id,
    /// What is above and left of what can be seen.
    pub offset: Vec2,
    pub room: Vec2,
    pub inside: Vec2,
    want: Option<Vec2>,
    /// It gets the keys as soon as it is drawn.
    pub takes_keys: bool,
}

/// What a stage is for screen readers, and how it behaves.
#[derive(Clone, Copy)]
pub struct Manner {
    pub name: &'static str,
    pub role: Role,
    /// A mouse takes hold of what is in it.
    pub drags: bool,
    /// Shows a ring while it has the keys.
    pub ring: bool,
}

impl Manner {
    pub const fn plain(name: &'static str) -> Self {
        Self {
            name,
            role: Role::Group,
            drags: false,
            ring: true,
        }
    }
}

impl Stage {
    pub fn new() -> Self {
        let number = STAGES.fetch_add(1, Ordering::Relaxed);
        Self {
            id: Id::unique(("viewer stage", number)),
            offset: Vec2::ZERO,
            room: Vec2::ZERO,
            inside: Vec2::ZERO,
            want: None,
            takes_keys: false,
        }
    }

    pub fn has_keys(&self, ui: &Ui) -> bool {
        ui.memory(|memory| memory.has_focus(self.id))
    }

    pub fn is_wide(&self) -> bool {
        self.inside.x > self.room.x + 1.0
    }

    /// Where it is, or will be in the next frame.
    pub fn place(&self) -> Vec2 {
        self.want.unwrap_or(self.offset)
    }

    /// `inside` is what it will have then.
    pub fn go_to(&mut self, place: Vec2, inside: Vec2) {
        let most = (inside - self.room).max(Vec2::ZERO);
        self.want = Some(place.clamp(Vec2::ZERO, most));
    }

    pub fn scroll_by(&mut self, by: Vec2) {
        self.go_to(self.place() + by, self.inside);
    }

    /// Brings a part into the middle, if it cannot be seen.
    pub fn reveal(&mut self, part: Rect) {
        let place = self.place();
        let seen = Rect::from_min_size(place.to_pos2(), self.room);
        let mut to = place;
        if part.top() < seen.top() || part.bottom() > seen.bottom() {
            to.y = part.center().y - self.room.y / 2.0;
        }
        if part.left() < seen.left() + 8.0 {
            to.x = part.left() - 60.0;
        } else if part.right() > seen.right() - 8.0 {
            to.x = part.right() + 60.0 - self.room.x;
        }
        if to != place {
            self.go_to(to, self.inside);
        }
    }

    /// Moves the contents. Returns whether the key does that.
    pub fn key(&mut self, key: Key) -> bool {
        let page = self.room.y * 0.9;
        let by = match key {
            Key::ArrowDown => vec2(0.0, LINE),
            Key::ArrowUp => vec2(0.0, -LINE),
            Key::ArrowRight => vec2(LINE, 0.0),
            Key::ArrowLeft => vec2(-LINE, 0.0),
            Key::PageDown => vec2(0.0, page),
            Key::PageUp => vec2(0.0, -page),
            Key::Home => vec2(0.0, -self.inside.y),
            Key::End => vec2(0.0, self.inside.y),
            _ => return false,
        };
        self.scroll_by(by);
        true
    }

    /// Fills the rest of `ui`. The contents get the part of them that can be seen.
    pub fn show<R>(
        &mut self,
        ui: &mut Ui,
        manner: Manner,
        contents: impl FnOnce(&mut Ui, Rect) -> R,
    ) -> R {
        let all = ui.available_rect_before_wrap();
        ui.painter().rect_filled(all, 0.0, Palette::of(ui).page);
        let response = ui.interact(all, self.id, Sense::click());
        response.widget_info(|| WidgetInfo::labeled(manner.role, true, manner.name));
        if response.clicked() || std::mem::take(&mut self.takes_keys) {
            response.request_focus();
        }
        self.room = all.size();
        let mut area = ScrollArea::both()
            .id_salt(self.id)
            .auto_shrink(false)
            .scroll_source(ScrollSource {
                drag: match manner.drags {
                    true => DragScroll::Always,
                    false => DragScroll::OnTouch,
                },
                ..ScrollSource::default()
            });
        if let Some(want) = self.want.take() {
            area = area.scroll_offset(want);
        }
        let shown = ui
            .scope_builder(UiBuilder::new().max_rect(all), |ui| {
                ui.set_clip_rect(all.intersect(ui.clip_rect()));
                area.show_viewport(ui, contents)
            })
            .inner;
        self.offset = shown.state.clamped_offset();
        self.inside = shown.content_size;
        ui.advance_cursor_after_rect(all);
        if response.has_focus() {
            // The arrows move what is in it, and Escape is for the viewer.
            let filter = EventFilter {
                tab: false,
                horizontal_arrows: true,
                vertical_arrows: true,
                escape: true,
            };
            ui.memory_mut(|memory| memory.set_focus_lock_filter(self.id, filter));
            if manner.ring && by_key(ui) {
                let stroke = Stroke::new(2.0, Palette::of(ui).accent);
                let painter = ui.painter().with_clip_rect(all);
                painter.rect_stroke(all, 0.0, stroke, StrokeKind::Inside);
            }
        }
        shown.inner
    }
}

fn noted() -> Id {
    Id::unique("viewer keys are in use")
}

/// Notes whether the Human uses the keys or the pointer now.
pub fn note_hand(ui: &Ui) {
    let (key, press) = ui.input(|input| {
        let key = input
            .events
            .iter()
            .any(|event| matches!(event, Event::Key { pressed: true, .. }));
        (key, input.pointer.any_pressed())
    });
    if key || press {
        ui.data_mut(|data| data.insert_temp(noted(), key));
    }
}

pub fn by_key(ui: &Ui) -> bool {
    ui.data(|data| data.get_temp(noted())).unwrap_or(false)
}
