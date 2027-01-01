//! Tabs, of which one is shown at a time. They look like the buttons of `sections`, and
//! the same keys go from one to the next.

use eframe::egui::{Align, Context, Id, Rect, ScrollArea, Sense, Ui, Vec2, vec2};

use super::{
    column, heading,
    sections::{BESIDE, Part, Read, jump, wanted, within},
};
use crate::theme;

/// Shows the tabs and what is in the chosen one. `of` is the tab that a part is in, so
/// that `go_to` leads to parts as well.
pub fn tabs(
    ui: &mut Ui,
    name: &str,
    tabs: &[Part<'_>],
    of: impl Fn(&str) -> Option<usize>,
    mut contents: impl FnMut(&mut Ui, &str),
) {
    let id = Id::unique(("tabs", name));
    let mut read: Read = ui.data(|data| data.get_temp(id)).unwrap_or_default();
    if let Some(part) = ui.data_mut(|data| data.remove_temp::<&'static str>(wanted(name)))
        && let Some(index) = of(part)
    {
        read.now = index;
        ui.data_mut(|data| data.insert_temp(reached(), (part, FRAMES)));
    }
    let place = ui.available_rect_before_wrap();
    if theme::is_narrow(ui.ctx()) {
        ScrollArea::horizontal()
            .id_salt((name, "tabs"))
            .scroll_bar_visibility(eframe::egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 24.0;
                    for index in 0..tabs.len() {
                        jump(ui, name, tabs, index, &mut read, false);
                    }
                });
            });
        ui.add_space(4.0);
        page(ui, name, tabs[read.now].id, &mut contents);
    } else {
        let (left, right) = place.split_left_right_at_x(place.left() + BESIDE);
        within(ui, left, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            for index in 0..tabs.len() {
                jump(ui, name, tabs, index, &mut read, true);
            }
        });
        within(ui, right.with_min_x(right.left() + 32.0), |ui| {
            page(ui, name, tabs[read.now].id, &mut contents);
        });
        ui.advance_cursor_after_rect(place);
    }
    if read.jump.take().is_some() {
        ui.ctx().request_repaint();
    }
    ui.data_mut(|data| data.insert_temp(id, read));
}

/// Each tab keeps its own place.
fn page(ui: &mut Ui, name: &str, tab: &str, contents: &mut impl FnMut(&mut Ui, &str)) {
    column(ui, &format!("{name} {tab}"), theme::WIDEST, |ui| {
        ui.add_space(4.0);
        ui.push_id(tab, |ui| contents(ui, tab));
    });
}

/// The part where a link leads.
fn reached() -> Id {
    Id::unique("reached part")
}

/// Rows know their height only after they were drawn once, so the view follows the part
/// for this many frames.
const FRAMES: u8 = 4;

fn take_reached(ctx: &Context, part: &str) -> bool {
    let known: Option<(&'static str, u8)> = ctx.data(|data| data.get_temp(reached()));
    let Some((name, left)) = known.filter(|(name, _)| *name == part) else {
        return false;
    };
    ctx.data_mut(|data| match left {
        1 => data.remove_temp::<(&'static str, u8)>(reached()).is_some(),
        _ => {
            data.insert_temp(reached(), (name, left - 1));
            true
        }
    });
    ctx.request_repaint();
    true
}

/// A part of a tab: its title, what it is for, and the rest.
pub fn part(ui: &mut Ui, id: &str, title: &str, about: &str, contents: impl FnOnce(&mut Ui)) {
    let name = Id::unique(("part of a tab", id));
    let place = heading(ui, title).rect;
    let is_reached = take_reached(ui.ctx(), id);
    // Nothing can be done there, so Tab alone does not stop at it.
    let sense = match is_reached || ui.memory(|memory| memory.has_focus(name)) {
        true => Sense::focusable_noninteractive(),
        false => Sense::hover(),
    };
    let response = ui.interact(place, name, sense);
    response.widget_info(|| {
        eframe::egui::WidgetInfo::labeled(eframe::egui::Role::Heading, true, title)
    });
    if is_reached {
        response.request_focus();
        let seen = ui.clip_rect().height();
        let rect = Rect::from_min_size(place.min, vec2(1.0, seen));
        ui.scroll_to_rect(rect, Some(Align::TOP));
    }
    if !about.is_empty() {
        super::details(ui, about);
    }
    ui.push_id(id, contents);
    ui.allocate_space(Vec2::new(0.0, 20.0));
}
