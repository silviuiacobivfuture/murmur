//! One long page instead of tabs, with a button for each part that leads there.

use eframe::egui::{
    Align, Align2, Context, CornerRadius, Id, Key, Layout, Modifiers, Rect, Response, Role,
    ScrollArea, Sense, Ui, Vec2, WidgetInfo, scroll_area::ScrollBarVisibility,
    style::ScrollAnimation, vec2,
};

use super::{CardRow, column, focus_ring, icon};
use crate::{
    icons,
    theme::{self, Palette, Tone},
};

/// One part of the page. The id tells it from the others.
#[derive(Clone)]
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
pub(super) const BESIDE: f32 = 248.0;
/// How far below the upper edge a part may begin to be the one that is read.
const NEAR: f32 = 24.0;

#[derive(Clone, Copy, Default)]
pub(super) struct Read {
    pub(super) now: usize,
    /// Where to go in this frame.
    pub(super) jump: Option<usize>,
    /// A short part near the end cannot reach the top, so its place alone would
    /// not tell that it was chosen. This holds until the Human scrolls.
    pub(super) is_held: bool,
}

/// Goes to a part of the page with this name as soon as it is shown.
pub fn go_to(ctx: &Context, name: &str, part: &'static str) {
    ctx.data_mut(|data| data.insert_temp(wanted(name), part));
}

pub(super) fn wanted(name: &str) -> Id {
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
    let is_wide = !theme::is_narrow(ui.ctx());
    let before = read.now;
    let place = ui.available_rect_before_wrap();
    if is_wide {
        let (left, right) = place.split_left_right_at_x(place.left() + BESIDE);
        within(ui, left, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            for index in 0..parts.len() {
                jump(ui, name, parts, index, &mut read, true);
            }
        });
        let right = right.with_min_x(right.left() + 32.0);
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
                    ui.spacing_mut().item_spacing.x = 24.0;
                    for index in 0..parts.len() {
                        jump(ui, name, parts, index, &mut read, false);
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

pub(super) fn within(ui: &mut Ui, place: Rect, contents: impl FnOnce(&mut Ui)) {
    let down = Layout::top_down(Align::Min);
    let builder = eframe::egui::UiBuilder::new().max_rect(place).layout(down);
    contents(&mut ui.new_child(builder));
}

/// One word that leads to its part, in a list beside the page or on a line above
/// it. They are one stop of the Tab key, and the arrows go from one to the next.
pub(super) fn jump(
    ui: &mut Ui,
    name: &str,
    parts: &[Part<'_>],
    index: usize,
    read: &mut Read,
    is_beside: bool,
) {
    let p = Palette::of(ui);
    let part = &parts[index];
    let id = |index: usize| Id::unique(("jump", name, parts[index].id));
    let selected = read.now == index;
    let is_marked = ui.memory(|memory| memory.has_focus(id(index)));
    let color = if selected { p.text } else { p.soft };
    let font = theme::medium(theme::BODY);
    let word = ui.painter().layout_no_wrap(part.title.into(), font, color);
    let size = match is_beside {
        true => vec2(BESIDE, theme::pressable(ui, 40.0)),
        false => vec2(word.size().x, 44.0),
    };
    let (_, place) = ui.allocate_space(size);
    let place = match is_beside {
        true => place.translate(vec2(-8.0, 0.0)),
        false => place,
    };
    let sense = match selected || is_marked {
        true => Sense::click(),
        // The arrows lead there.
        false => Sense::CLICK,
    };
    let pressed = ui.interact(place, id(index), sense);
    pressed.widget_info(|| WidgetInfo::selected(Role::Tab, true, selected, part.title));
    let painter = ui.painter();
    if is_beside {
        let fill = match selected {
            true => p.selected,
            false => p.raised.gamma_multiply(super::button::warmth(ui, &pressed)),
        };
        painter.rect_filled(place, CornerRadius::same(theme::RADIUS), fill);
        let middle = Align2::LEFT_CENTER;
        let at = place.left_center() + vec2(8.0, 0.0);
        painter.text(at, middle, part.glyph, theme::icon(theme::ICON_LIST), color);
        let at = at + vec2(theme::ICON_LIST + 12.0, -word.size().y / 2.0);
        painter.galley(at, word, color);
    } else {
        if selected {
            let mut line = place;
            line.min.y = place.bottom() - 6.0;
            line.set_height(2.5);
            painter.rect_filled(line, CornerRadius::same(2), p.accent);
        }
        let at = place.left_center() - vec2(0.0, word.size().y / 2.0);
        painter.galley(at, word, color);
    }
    focus_ring(ui, &pressed, theme::RADIUS);
    let mut chosen = pressed.clicked().then_some(index);
    if is_marked {
        super::marks::note_choice(ui.ctx(), pressed.id);
        chosen = stepped(ui, index, parts.len()).or(chosen);
    }
    if let Some(next) = chosen {
        if next != index {
            ui.memory_mut(|memory| memory.request_focus(id(next)));
        }
        *read = Read {
            now: next,
            jump: Some(next),
            is_held: true,
        };
    }
    let shown = Id::unique(("shown", name));
    // On a phone the words are wider than the window.
    if selected && ui.data(|data| data.get_temp::<usize>(shown)) != Some(index) {
        ui.data_mut(|data| data.insert_temp(shown, index));
        pressed.scroll_to_me(Some(Align::Center));
    }
}

/// Where the arrows lead from the word that has the keyboard.
fn stepped(ui: &Ui, index: usize, count: usize) -> Option<usize> {
    let pressed = |key| ui.input_mut(|input| input.consume_key(Modifiers::NONE, key));
    let last = count.saturating_sub(1);
    if pressed(Key::ArrowDown) || pressed(Key::ArrowRight) {
        return Some((index + 1).min(last));
    }
    if pressed(Key::ArrowUp) || pressed(Key::ArrowLeft) {
        return Some(index.saturating_sub(1));
    }
    None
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
        // Room for the frame around the first title.
        ui.add_space(4.0);
        let top = ui.cursor().top();
        let mut begun = 0;
        let held = Id::unique(("heights", name));
        let before: Vec<f32> = ui.data(|data| data.get_temp(held)).unwrap_or_default();
        let (mut heights, mut moved) = (Vec::new(), 0.0);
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
            // On a narrow window the chosen word right above says the same.
            let is_told = index == 0 && theme::is_narrow(ui.ctx()) && part.folded.is_none();
            title(ui, name, part, (is_reached, is_told), seen.height());
            if part.is_open(ui, name) {
                ui.push_id(part.id, |ui| contents(ui, part.id));
                ui.add_space(12.0);
            }
            let height = ui.cursor().top() - begins;
            let was = before.get(index).copied().unwrap_or(height);
            if begins + was <= seen.top() {
                moved += height - was;
            }
            heights.push(height);
        }
        // An answer that makes a part above higher does not move what is read.
        if before.len() == parts.len() && moved.abs() > 0.5 {
            ui.scroll_with_delta_animation(vec2(0.0, -moved), ScrollAnimation::none());
            ui.ctx().request_repaint();
        }
        ui.data_mut(|data| data.insert_temp(held, heights));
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
fn title(
    ui: &mut Ui,
    name: &str,
    part: &Part<'_>,
    (is_reached, is_told): (bool, bool),
    height: f32,
) {
    let id = Id::unique(("part", name, part.id));
    let response = match &part.folded {
        Some(state) => {
            // The frame around it begins left of what scrolls.
            let clip = ui.clip_rect();
            ui.set_clip_rect(clip.expand2(vec2(12.0, 0.0)));
            let response = fold(ui, (name, id), part, state);
            ui.set_clip_rect(clip);
            response
        }
        None => {
            let place = match is_told {
                true => ui.allocate_exact_size(Vec2::splat(1.0), Sense::hover()).0,
                false => super::heading(ui, part.title).rect,
            };
            // Nothing can be done there, so Tab alone does not stop at it.
            let sense = match is_reached || ui.memory(|memory| memory.has_focus(id)) {
                true => Sense::focusable_noninteractive(),
                false => Sense::hover(),
            };
            let response = ui.interact(place, id, sense);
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
        height: 28.0,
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
