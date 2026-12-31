//! One long page instead of tabs, with a button for each part that leads there.

use eframe::egui::{
    Align, Context, Id, Layout, Rect, Response, Role, ScrollArea, Sense, Ui, Vec2, WidgetInfo,
    scroll_area::ScrollBarVisibility, vec2,
};

use super::{CardRow, PADDING, Row, column, focus_ring, icon, row};
use crate::{
    icons,
    theme::{self, Tone},
};

/// One part of the page. The id tells it from the others.
pub struct Part<'a> {
    pub id: &'a str,
    pub glyph: &'a str,
    pub title: &'a str,
    /// What it says while it is closed. `None` for a part that is always open.
    pub folded: Option<String>,
}

impl Part<'_> {
    fn is_open(&self, ui: &Ui, name: &str) -> bool {
        self.folded.is_none() || ui.data(|data| data.get_temp(opened(name, self.id)) == Some(true))
    }
}

/// Whether the Human opened a part that is closed at first.
fn opened(name: &str, part: &str) -> Id {
    Id::unique(("opened part", name, part))
}

/// How wide the buttons are beside the page.
const BESIDE: f32 = 204.0;
/// Below this width of the window they are above it.
const TWO_COLUMNS: f32 = 900.0;
/// How far below the upper edge a part may begin to be the one that is read.
const NEAR: f32 = 24.0;

#[derive(Clone, Copy, Default)]
struct Read {
    now: usize,
    /// Where to go in this frame.
    jump: Option<usize>,
    /// A short part near the end cannot reach the top, so its place alone would
    /// not tell that it was chosen. This holds until the Human scrolls.
    is_held: bool,
}

/// Goes to a part of the page with this name as soon as it is shown.
pub fn go_to(ctx: &Context, name: &str, part: &'static str) {
    ctx.data_mut(|data| data.insert_temp(wanted(name), part));
}

fn wanted(name: &str) -> Id {
    Id::unique(("wanted part", name))
}

/// Shows the parts one below the other. `contents` gets the id of each.
pub fn sections(
    ui: &mut Ui,
    name: &str,
    parts: &[Part<'_>],
    mut contents: impl FnMut(&mut Ui, &str),
) {
    let id = Id::unique(("sections", name));
    let mut read: Read = ui.data(|data| data.get_temp(id)).unwrap_or_default();
    if let Some(part) = ui.data_mut(|data| data.remove_temp::<&'static str>(wanted(name)))
        && let Some(index) = parts.iter().position(|one| one.id == part)
    {
        read = Read {
            now: index,
            jump: Some(index),
            is_held: true,
        };
    }
    let is_wide = ui.ctx().content_rect().width() >= TWO_COLUMNS;
    let before = read.now;
    let place = ui.available_rect_before_wrap();
    if is_wide {
        let (left, right) = place.split_left_right_at_x(place.left() + BESIDE);
        within(ui, left, |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            for (index, part) in parts.iter().enumerate() {
                jump(ui, name, part, index, &mut read, BESIDE);
            }
        });
        let right = right.with_min_x(right.left() + NEAR);
        within(ui, right, |ui| {
            page(ui, name, parts, &mut read, &mut contents)
        });
        ui.advance_cursor_after_rect(place);
    } else {
        ScrollArea::horizontal()
            .id_salt((name, "jumps"))
            .scroll_bar_visibility(ScrollBarVisibility::AlwaysHidden)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    for (index, part) in parts.iter().enumerate() {
                        let width = needed(ui, part);
                        jump(ui, name, part, index, &mut read, width);
                    }
                });
            });
        ui.add_space(4.0);
        page(ui, name, parts, &mut read, &mut contents);
    }
    if read.now != before || read.jump.is_some() {
        ui.ctx().request_repaint();
    }
    ui.data_mut(|data| data.insert_temp(id, read));
}

fn within(ui: &mut Ui, place: Rect, contents: impl FnOnce(&mut Ui)) {
    let down = Layout::top_down(Align::Min);
    let builder = eframe::egui::UiBuilder::new().max_rect(place).layout(down);
    contents(&mut ui.new_child(builder));
}

fn needed(ui: &Ui, part: &Part<'_>) -> f32 {
    let font = theme::medium(theme::BODY);
    let unset = eframe::egui::Color32::PLACEHOLDER;
    let word = ui
        .painter()
        .layout_no_wrap(part.title.into(), font, unset)
        .size();
    word.x + theme::ICON + 10.0 + 2.0 * PADDING + 1.0
}

fn jump(ui: &mut Ui, name: &str, part: &Part<'_>, index: usize, read: &mut Read, width: f32) {
    let height = theme::control(ui);
    let selected = read.now == index;
    let down = Layout::top_down(Align::Min);
    let line = Row {
        id: Id::unique(("jump", name, part.id)),
        height,
        selected,
        bleed: 0.0,
        name: part.title,
    };
    let pressed = ui
        .allocate_ui_with_layout(vec2(width, height), down, |ui| {
            row(ui, &line, |ui| {
                icon(ui, part.glyph, theme::ICON, Tone::Plain);
                let tone = (!selected).then_some(Tone::Plain);
                super::text(ui, part.title, theme::medium(theme::BODY), tone);
            })
        })
        .inner;
    if pressed.clicked() {
        *read = Read {
            now: index,
            jump: Some(index),
            is_held: true,
        };
    }
    let shown = Id::unique(("shown", name));
    // On a phone the buttons are wider than the window.
    if selected && ui.data(|data| data.get_temp::<usize>(shown)) != Some(index) {
        ui.data_mut(|data| data.insert_temp(shown, index));
        pressed.scroll_to_me(Some(Align::Center));
    }
}

fn page(
    ui: &mut Ui,
    name: &str,
    parts: &[Part<'_>],
    read: &mut Read,
    contents: &mut impl FnMut(&mut Ui, &str),
) {
    let is_turned = ui.input(|input| input.smooth_scroll_delta() != Vec2::ZERO);
    column(ui, name, theme::WIDEST, |ui| {
        let seen = ui.clip_rect();
        let top = ui.cursor().top();
        let mut begun = 0;
        let jump = read.jump.take();
        for (index, part) in parts.iter().enumerate() {
            let begins = ui.cursor().top();
            if begins <= seen.top() + NEAR {
                begun = index;
            }
            let is_reached = jump == Some(index);
            if is_reached && part.folded.is_some() {
                ui.data_mut(|data| data.insert_temp(opened(name, part.id), true));
            }
            title(ui, name, part, is_reached, seen.height());
            if part.is_open(ui, name) {
                ui.push_id(part.id, |ui| contents(ui, part.id));
                ui.add_space(NEAR);
            }
        }
        let is_scrolled = top < seen.top() - 1.0;
        if is_scrolled && ui.cursor().top() + NEAR <= seen.bottom() + 2.0 {
            begun = parts.len().saturating_sub(1);
        }
        read.is_held &= !is_turned;
        if !read.is_held {
            read.now = begun;
        }
    });
}

/// The title of a part, which has the focus after a jump: the keyboard and a
/// screen reader go on from there.
fn title(ui: &mut Ui, name: &str, part: &Part<'_>, is_reached: bool, height: f32) {
    let id = Id::unique(("part", name, part.id));
    let response = match &part.folded {
        Some(state) => fold(ui, (name, id), part, state),
        None => {
            let drawn = super::heading(ui, part.title);
            let response = ui.interact(drawn.rect, id, Sense::focusable_noninteractive());
            response.widget_info(|| WidgetInfo::labeled(Role::Heading, true, part.title));
            response
        }
    };
    if is_reached {
        response.request_focus();
        let rect = Rect::from_min_size(response.rect.min, vec2(1.0, height));
        ui.scroll_to_rect(rect, Some(Align::TOP));
    }
    if part.folded.is_some() {
        return;
    }
    let mut around = response;
    around.rect = around.rect.expand(4.0);
    // Its own request to be seen would undo the jump.
    if around.has_focus() && !around.gained_focus() {
        // It begins at the edge of what scrolls.
        let clip = ui.clip_rect();
        ui.set_clip_rect(clip.expand2(vec2(4.0, 0.0)));
        focus_ring(ui, &around, 4);
        ui.set_clip_rect(clip);
    }
}

/// The title of a part that opens and closes, with how things are.
fn fold(ui: &mut Ui, (name, id): (&str, Id), part: &Part<'_>, state: &str) -> Response {
    let is_open = part.is_open(ui, name);
    let verb = if is_open { "Close" } else { "Open" };
    let line = CardRow {
        id,
        height: 24.0,
        name: &format!("{verb} {}: {state}", part.title),
        blocked: None,
    };
    let pressed = line.show(ui, |ui| {
        let caret = if is_open {
            icons::CARET_DOWN
        } else {
            icons::CARET_RIGHT
        };
        icon(ui, caret, theme::ICON, Tone::Plain);
        super::heading(ui, part.title);
        super::text(ui, state, theme::regular(theme::SMALL), Some(Tone::Plain));
    });
    if pressed.clicked() {
        ui.data_mut(|data| data.insert_temp(opened(name, part.id), !is_open));
    }
    pressed
}
