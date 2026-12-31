use eframe::egui::{Align, Id, Layout, Rect, ScrollArea, Ui, UiBuilder, Vec2};

use crate::{
    herdr::look,
    theme::{self, FRAME},
};

/// The room at each side of a view, whose parts stay in one frame in the middle
/// of what is right of the navigation.
pub fn space_beside(ui: &Ui, width: f32) -> f32 {
    let least = match theme::is_narrow(ui.ctx()) {
        _ if ui.ctx().content_rect().width() < 360.0 => 12.0,
        true => 16.0,
        false => 32.0,
    };
    ((width - FRAME) / 2.0).max(least)
}

/// Lets something scroll at the edge of the window, with the bar in the room
/// beside the frame. The contents get the width that is left for them.
pub fn to_edge<R>(ui: &mut Ui, contents: impl FnOnce(&mut Ui, f32) -> R) -> R {
    let place = ui.available_rect_before_wrap();
    let width = place.width();
    let end = ui.ctx().content_rect().right();
    let beside = end - place.right();
    if look::is_on(ui) || !(0.0..=800.0).contains(&beside) {
        return contents(ui, width - 6.0);
    }
    let all = Rect::from_min_max(place.min, eframe::egui::pos2(end, place.bottom()));
    let down = Layout::top_down(Align::Min);
    let mut wide = ui.new_child(UiBuilder::new().max_rect(all).layout(down));
    wide.set_clip_rect(all.intersect(ui.clip_rect().union(all)));
    let result = contents(&mut wide, width);
    ui.advance_cursor_after_rect(place);
    result
}

/// A scrolling column that fills the rest of the view, with the content kept to
/// a readable width.
pub fn column<R>(ui: &mut Ui, id: &str, widest: f32, contents: impl FnOnce(&mut Ui) -> R) -> R {
    to_edge(ui, |ui, width| {
        let width = width.min(widest);
        ScrollArea::vertical()
            .id_salt(id)
            .auto_shrink(false)
            .show(ui, |ui| {
                super::marks::follow(ui);
                let down = Layout::top_down(Align::Min);
                ui.allocate_ui_with_layout(Vec2::new(width, 0.0), down, |ui| {
                    ui.set_width(width);
                    let result = contents(ui);
                    ui.add_space(32.0);
                    result
                })
                .inner
            })
            .inner
    })
}

/// Rows of one height, of which only the visible ones are drawn, and one more
/// at each side for the keys. `reveal` scrolls to one of them.
pub fn rows(
    ui: &mut Ui,
    id: &str,
    (height, count): (f32, usize),
    reveal: Option<usize>,
    mut draw: impl FnMut(&mut Ui, usize),
) -> std::ops::Range<usize> {
    let tall = height + ui.spacing().item_spacing.y;
    let area = ScrollArea::vertical().id_salt(id).auto_shrink(false);
    let output = area.show_viewport(ui, |ui, viewport| {
        super::marks::follow(ui);
        ui.set_height(count as f32 * tall);
        // The bar is thin until it is used, but must not cover anything then.
        let width = (ui.available_width() - 6.0).max(0.0);
        let place = |index: usize| {
            let corner = ui.max_rect().min + Vec2::new(0.0, index as f32 * tall);
            Rect::from_min_size(corner, Vec2::new(width, height))
        };
        let first = (viewport.min.y / tall).floor().max(0.0) as usize;
        let last = (viewport.max.y / tall).ceil().max(0.0) as usize;
        let all = place(first.saturating_sub(1)).with_max_y(ui.max_rect().bottom());
        if let Some(index) = reveal {
            ui.scroll_to_rect(place(index), None);
        }
        ui.scope_builder(UiBuilder::new().max_rect(all), |ui| {
            for index in first.saturating_sub(1)..(last + 1).min(count) {
                draw(ui, index);
            }
        });
        first..last.min(count)
    });
    output.inner
}

/// So that what gets the focus next is there already.
const NEAR: f32 = 200.0;

/// Draws something only if it is near what can be seen. Its place is kept from
/// the last time it was. Before that it is as high as `guess`, and a few
/// are measured in each frame, so that opening a view does not take longer.
pub fn lazily(
    ui: &mut Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    guess: f32,
    contents: impl FnOnce(&mut Ui),
) {
    let width = ui.available_width();
    let id = ui.scope_id().with(id);
    let known: Option<Vec2> = ui.data(|data| data.get_temp(id));
    let known = known.filter(|size| size.x == width);
    let size = known.unwrap_or(Vec2::new(width, guess));
    let place = Rect::from_min_size(ui.cursor().min, size);
    let is_near = ui.is_rect_visible(place.expand(NEAR));
    if !is_near && (known.is_some() || !is_next(ui)) {
        ui.allocate_space(size);
        return;
    }
    let drawn = ui.push_id(id, contents);
    let size = Vec2::new(width, drawn.response.rect.height());
    if known != Some(size) {
        ui.data_mut(|data| data.insert_temp(id, size));
    }
}

/// Whether this is one of the few out of sight that are measured in this frame.
fn is_next(ui: &Ui) -> bool {
    const FEW: u32 = 4;
    let (id, now) = (Id::unique("measured"), ui.ctx().cumulative_pass_nr());
    ui.ctx().request_repaint();
    ui.data_mut(|data| {
        let (last, count) = data.get_temp_mut_or(id, (now, 0));
        if *last != now {
            (*last, *count) = (now, 0);
        }
        *count += 1;
        *count <= FEW
    })
}
