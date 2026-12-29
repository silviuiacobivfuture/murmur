//! The few parts that everything here is made of.

use eframe::egui::{
    self, Align2, Color32, EventFilter, FontId, Id, Key, Modifiers, Rect, Response, Role, Sense,
    Stroke, StrokeKind, TextFormat, Ui, Vec2, WidgetInfo,
    text::{LayoutJob, TextWrapping},
    vec2,
};

use super::look::{self, LINE};
use crate::{
    kit,
    theme::{self, Palette},
    whose::{Named, Place},
};

/// A piece of a line.
pub struct Bit {
    text: String,
    color: Color32,
    font: FontId,
}

pub fn bit(text: impl Into<String>, color: Color32) -> Bit {
    Bit {
        text: text.into(),
        color,
        font: look::regular(),
    }
}

impl Bit {
    pub fn bold(mut self) -> Self {
        self.font = look::bold();
        self
    }

    pub fn small(mut self) -> Self {
        self.font.size = theme::SMALL;
        self
    }
}

fn galley(ui: &Ui, bits: &[Bit], width: f32) -> std::sync::Arc<egui::Galley> {
    let mut job = LayoutJob {
        wrap: TextWrapping::truncate_at_width(width.max(0.0)),
        ..LayoutJob::default()
    };
    for bit in bits {
        let format = TextFormat::simple(bit.font.clone(), bit.color);
        job.append(&bit.text, 0.0, format);
    }
    ui.painter().layout_job(job)
}

/// Writes one line in the middle of a place, cut at its end if it is too long.
/// Returns how wide it is.
pub fn write(ui: &Ui, place: Rect, bits: &[Bit]) -> f32 {
    let galley = galley(ui, bits, place.width());
    let width = galley.size().x;
    let top = place.center().y - galley.size().y / 2.0;
    let color = Palette::of(ui).text;
    ui.painter()
        .galley(egui::pos2(place.left(), top), galley, color);
    width
}

/// The same for text that has no other name for screen readers.
pub fn say(ui: &Ui, place: Rect, bits: &[Bit]) -> f32 {
    let text: String = bits.iter().map(|bit| bit.text.as_str()).collect();
    let id = ui.scope_id().with(("said", &text));
    let response = ui.interact(place, id, Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, &text));
    write(ui, place, bits)
}

/// The same at the right end.
pub fn write_right(ui: &Ui, place: Rect, bits: &[Bit]) -> f32 {
    let galley = galley(ui, bits, place.width());
    let width = galley.size().x;
    let place = Align2::RIGHT_CENTER.align_size_within_rect(galley.size(), place);
    ui.painter().galley(place.min, galley, Palette::of(ui).text);
    width
}

fn place_bits(place: &Place, letters: usize, color: Color32) -> [Bit; 2] {
    let mut icon = bit(kit::machine_icon(place.is_this), color);
    icon.font = theme::icon(theme::ICON_SMALL);
    [
        icon,
        bit(format!(" {}", place.within(letters)), color).bold(),
    ]
}

/// How wide a machine with its icon is.
pub fn place_width(ui: &Ui, place: &Place) -> f32 {
    let bits = place_bits(place, usize::MAX, Color32::PLACEHOLDER);
    galley(ui, &bits, f32::INFINITY).size().x
}

/// Writes a machine with its icon. Of a name before it the end is cut first.
/// Returns how wide it is.
pub fn write_place(ui: &Ui, line: Rect, place: &Place, color: Color32) -> f32 {
    let icon = place_width(
        ui,
        &Place {
            agent: None,
            machine: String::new(),
            ..*place
        },
    );
    // Widths are rounded, and a part of a letter less must not cost a whole one.
    let letters = ((line.width() - icon) / look::ch(ui) + 0.3).max(0.0) as usize;
    let line = line.with_max_x(line.right() + 0.5 * look::ch(ui));
    write(ui, line, &place_bits(place, letters, color))
}

/// How wide a title with its machine is.
pub fn named_width(ui: &Ui, named: &Named) -> f32 {
    let ch = look::ch(ui);
    let title = match named.is_address() {
        true => 0.0,
        false => named.title.chars().count() as f32 * ch + ch,
    };
    match &named.place {
        Some(place) => title + place_width(ui, place),
        None => title - ch,
    }
}

/// Writes a title and its machine: beside each other, or below each other if
/// there is room for two lines and not for one.
pub fn write_named(ui: &Ui, area: Rect, named: &Named, color: Color32) {
    let title = [bit(&named.title, color).bold()];
    let Some(place) = &named.place else {
        write(ui, area, &title);
        return;
    };
    if named.is_address() {
        write_place(ui, area, place, color);
        return;
    }
    let soft = match color == Palette::of(ui).text {
        true => Palette::of(ui).soft,
        false => color,
    };
    if named_width(ui, named) > area.width() && area.height() >= 2.0 * LINE {
        let line = area.with_min_y(area.center().y - LINE);
        let line = line.with_max_y(area.center().y);
        write(ui, line, &title);
        write_place(ui, line.translate(vec2(0.0, LINE)), place, soft);
        return;
    }
    let ch = look::ch(ui);
    let room = (area.width() - place_width(ui, place) - ch).max(4.0 * ch);
    let wide = write(
        ui,
        area.with_max_x(area.left() + room.min(area.width())),
        &title,
    );
    let rest = area.with_min_x((area.left() + wide + ch).min(area.right()));
    write_place(ui, rest, place, soft);
}

/// How wide a word is that can be pressed.
pub fn word_width(ui: &Ui, text: &str) -> f32 {
    let ch = look::ch(ui);
    let least = if theme::is_small(ui) { 44.0 } else { 3.0 * ch };
    (text.chars().count() as f32 * ch + 2.0 * ch).max(least)
}

/// A word that can be pressed. `name` is for screen readers.
pub fn word_at(ui: &mut Ui, place: Rect, text: &str, name: &str, color: Color32) -> Response {
    let id = ui.scope_id().with(("word", name));
    let response = ui.interact(place, id, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
    let p = Palette::of(ui);
    let is_hovered = response.hovered();
    if is_hovered {
        ui.painter().rect_filled(place, 0.0, p.raised);
    }
    let color = if is_hovered { p.text } else { color };
    ui.painter().text(
        place.center(),
        Align2::CENTER_CENTER,
        text,
        look::regular(),
        color,
    );
    ring(ui, &response);
    response
}

/// The same in the usual flow.
pub fn word(ui: &mut Ui, text: &str, name: &str, color: Color32) -> Response {
    let size = vec2(word_width(ui, text), theme::pressable(ui, LINE));
    let (_, place) = ui.allocate_space(size);
    word_at(ui, place, text, name, color)
}

fn ring(ui: &Ui, response: &Response) {
    if response.has_focus() {
        let stroke = Stroke::new(2.0, Palette::of(ui).accent);
        ui.painter()
            .rect_stroke(response.rect, 0.0, stroke, StrokeKind::Inside);
        if response.gained_focus() {
            response.scroll_to_me(None);
        }
    }
}

/// A row that can be pressed as a whole. Its contents are drawn on it after.
pub fn row(ui: &mut Ui, place: Rect, id: Id, is_now: bool, name: &str) -> Response {
    let response = ui.interact(place, id, Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, is_now, name));
    let p = Palette::of(ui);
    let fill = match (is_now, response.hovered()) {
        (true, _) => Some(p.selected),
        (false, true) => Some(p.raised),
        (false, false) => None,
    };
    if let Some(fill) = fill {
        ui.painter().rect_filled(place, 0.0, fill);
    }
    ring(ui, &response);
    response
}

/// Lets the arrows go through rows that are numbered, also to one that is not
/// drawn yet.
pub fn arrows(ui: &Ui, row: &Response, index: usize, count: usize, id: impl Fn(usize) -> Id) {
    if !row.has_focus() {
        return;
    }
    let filter = EventFilter {
        vertical_arrows: true,
        ..EventFilter::default()
    };
    ui.memory_mut(|memory| memory.set_focus_lock_filter(row.id, filter));
    // The row that gets the focus is drawn after this one, and must not see it.
    let pressed = |key| ui.input_mut(|input| input.consume_key(Modifiers::NONE, key));
    let next = match (pressed(Key::ArrowDown), pressed(Key::ArrowUp)) {
        (true, _) => (index + 1).min(count.saturating_sub(1)),
        (_, true) => index.saturating_sub(1),
        _ => return,
    };
    ui.memory_mut(|memory| memory.request_focus(id(next)));
}

/// Rows of one height in an area that scrolls, after something at its top. Only
/// those that can be seen are drawn, and one more at each end for the arrows.
pub fn rows(
    ui: &mut Ui,
    place: Rect,
    salt: &str,
    (head, height, count): (f32, f32, usize),
    mut draw: impl FnMut(&mut Ui, Option<usize>, Rect),
) {
    let builder = egui::UiBuilder::new().id_salt(salt).max_rect(place);
    let mut area = ui.new_child(builder);
    area.set_clip_rect(place.intersect(ui.clip_rect()));
    let key = Id::unique(("rows", salt));
    let scrolled: Scrolled = ui.data(|data| data.get_temp(key)).unwrap_or_default();
    let mut scroll = egui::ScrollArea::vertical()
        .id_salt(salt)
        .auto_shrink(false);
    if let Some(wanted) = scrolled.wanted {
        scroll = scroll.vertical_scroll_offset(wanted);
    }
    let shown = scroll.show_viewport(&mut area, |ui, seen| {
        ui.set_height(head + height * count as f32);
        ui.set_width(place.width());
        let start = ui.max_rect().min;
        let at = |top: f32, tall: f32| {
            Rect::from_min_size(start + vec2(0.0, top), Vec2::new(place.width(), tall))
        };
        if head > 0.0 && seen.top() < head {
            draw(ui, None, at(0.0, head));
        }
        let first = ((seen.top() - head) / height).floor().max(1.0) as usize - 1;
        let last = ((seen.bottom() - head) / height).ceil().max(0.0) as usize + 1;
        for index in first..last.min(count) {
            draw(ui, Some(index), at(head + index as f32 * height, height));
        }
    });
    let now = shown.state.clamped_offset().y;
    ui.data_mut(|data| data.insert_temp(key, Scrolled { now, wanted: None }));
}

/// A border that can be dragged. Returns where the pointer drags it to.
pub fn border(
    ui: &mut Ui,
    place: Rect,
    id: Id,
    name: &str,
    is_upright: bool,
) -> Option<egui::Pos2> {
    let cursor = match is_upright {
        true => egui::CursorIcon::ResizeColumn,
        false => egui::CursorIcon::ResizeRow,
    };
    let response = ui
        .interact(place, id, Sense::drag())
        .on_hover_cursor(cursor);
    response.widget_info(|| WidgetInfo::labeled(Role::Splitter, true, name));
    if response.hovered() || response.dragged() {
        let color = Palette::of(ui).accent.gamma_multiply(0.35);
        ui.painter().rect_filled(place, 0.0, color);
    }
    response
        .interact_pointer_pos()
        .filter(|_| response.dragged())
}

/// Whether the right button was pressed here, and not on something above.
pub fn right_clicked(ui: &Ui, place: Rect) -> bool {
    let at = ui.input(|input| {
        let is_clicked = input.pointer.secondary_clicked();
        input.pointer.interact_pos().filter(|_| is_clicked)
    });
    is_on_top(ui, place, at)
}

/// Whether a button was just pressed down here.
pub fn pressed_down(ui: &Ui, place: Rect) -> bool {
    let at = ui.input(|input| {
        let is_down = input.pointer.primary_pressed();
        input.pointer.interact_pos().filter(|_| is_down)
    });
    is_on_top(ui, place, at)
}

fn is_on_top(ui: &Ui, place: Rect, at: Option<egui::Pos2>) -> bool {
    at.is_some_and(|at| {
        place.contains(at)
            && ui.clip_rect().contains(at)
            && ui
                .ctx()
                .layer_id_at(at)
                .is_none_or(|layer| layer == ui.layer_id())
    })
}

/// Where rows are scrolled to, and where they are to be in the next frame.
#[derive(Clone, Copy, Default)]
struct Scrolled {
    now: f32,
    wanted: Option<f32>,
}

/// Scrolls `rows` in the next frame, so that one of them can be seen.
pub fn scroll_rows(ui: &Ui, salt: &str, place: Rect, top: f32, height: f32) {
    let least = (top + height - place.height()).max(0.0).min(top);
    ui.data_mut(|data| {
        let scrolled: &mut Scrolled = data.get_temp_mut_or_default(Id::unique(("rows", salt)));
        scrolled.wanted = Some(scrolled.now.clamp(least, top));
    });
    ui.ctx().request_repaint();
}

/// Whether `/` was typed, which asks for the search and is not a part of it. On
/// many keyboards it has no key of its own.
pub fn takes_slash(ui: &Ui) -> bool {
    ui.input_mut(|input| {
        let before = input.events.len();
        let is_slash =
            |event: &egui::Event| matches!(event, egui::Event::Text(text) if text == "/");
        input.events.retain(|event| !is_slash(event));
        input.events.len() < before
    })
}
