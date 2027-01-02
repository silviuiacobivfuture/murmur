//! Draws the messages that can be seen, with what stands between them.

use super::*;
use crate::views::waiting;

/// Frames until the heights of what was opened are known.
const STILL: u8 = 4;

/// What stands between the messages, if anything changed since the last frame.
fn place(app: &App, with: &Recipient, entries: &[Entry], more: bool, layout: &mut Heights) {
    if !layout.items.place(app, with, entries, more) {
        return;
    }
    layout.folds = folds::Folds::of(app, with, entries, &layout.items);
    let folds = &layout.folds;
    layout.above = message_lines::above(entries, app.talk.fresh, |index| folds.hides_above(index));
}

/// Returns whether the start of what is loaded comes near.
pub(super) fn show(
    app: &mut App,
    ui: &mut Ui,
    with: &Recipient,
    layout: &mut Heights,
    width: f32,
) -> bool {
    app.swap_chat_work();
    let shown = &*app;
    let thread = shown.model.sorted.thread(with);
    let entries = thread.map_or(&[][..], |thread| &thread.entries);
    let more = shown.model.history.has_older();
    if (layout.width - width).abs() > 0.5 {
        layout.width = width;
        layout.known.clear();
        layout.items.forget_width();
    }
    place(shown, with, entries, more, layout);
    layout.folds.fit(ui);
    let top = if more { EARLIER } else { 0.0 };
    let view = ui.available_height();
    let (places, mut offset) = arrange(shown, ui, with, entries, layout, (top, view));
    if layout.still > 0 {
        layout.still -= 1;
        offset = layout.offset;
        ui.ctx().request_repaint();
    }
    let end = places.last().copied().unwrap_or(top);
    let height = end + layout.tail + BELOW;
    let mut area = ScrollArea::vertical()
        .id_salt(("messages", with))
        .auto_shrink(false);
    if !layout.is_reading || (layout.offset - offset).abs() > 0.5 {
        area = area.vertical_scroll_offset(offset);
    }
    let (mut wish, mut scrolled) = (None, offset);
    let (mut press, mut unfold) = (None, None);
    let mut asked = items::Asked::default();
    let (mut is_asked_again, mut is_sought) = (false, false);
    let output = area.show_viewport(ui, |ui, viewport| {
        kit::marks::follow(ui);
        ui.set_height(height);
        ui.set_width(width);
        scrolled = viewport.min.y;
        let origin = ui.max_rect().min;
        if more && viewport.min.y < top {
            let place = Rect::from_min_size(origin, Vec2::new(width, 28.0));
            ui.scope_builder(UiBuilder::new().max_rect(place), |ui| {
                ui.vertical_centered(|ui| match shown.model.history.failure.is_some() {
                    true => {
                        let button = Button::new("Load earlier messages").small();
                        let button = button.blocked(shown.model.blocked());
                        let failure = shown.model.history.failure.as_ref();
                        let why = failure.map(|one| text::clean(&one.message));
                        let tip = format!("They did not load: {}", why.unwrap_or_default());
                        is_asked_again = ui.add(button.tip(&tip)).clicked();
                    }
                    false => {
                        kit::faint(ui, "Loading earlier messages");
                    }
                });
            });
        }
        // One more at each side, where the keys can go.
        let first = places.partition_point(|at| *at <= viewport.min.y);
        let last = places.partition_point(|at| *at < viewport.max.y);
        let range = first.saturating_sub(2)..(last + 1).min(entries.len());
        let held = layout
            .held
            .take()
            .filter(|one| !range.contains(one) && *one < entries.len());
        for index in range.chain(held) {
            let (entry, at) = (&entries[index], places[index]);
            let tall = layout.of(entry);
            let corner = pos2(origin.x, origin.y + at);
            let fold = layout.folds.height(index);
            let mut line = corner - Vec2::new(0.0, fold);
            if fold > 0.0 {
                let place = Rect::from_min_size(line, Vec2::new(width, fold));
                unfold = layout.folds.draw(shown, ui, index, place).or(unfold.take());
            }
            if let Some(above) = layout.above.get(index) {
                let tall = above.height();
                line -= Vec2::new(0.0, tall);
                let place = Rect::from_min_size(line, Vec2::new(width, tall));
                message_lines::draw(ui, above, place);
            }
            if !layout.folds.hides_above(index) {
                let high = layout.items.height(index);
                let place = line - Vec2::new(0.0, high);
                let place = Rect::from_min_size(place, Vec2::new(width, high));
                layout.items.draw(shown, ui, index, place, &mut asked);
            }
            if layout.folds.hides(index) {
                continue;
            }
            let place = Rect::from_min_size(corner, Vec2::new(width, tall));
            let builder = drawn::part(ui, entry, place);
            let drawn = ui.scope_builder(builder, |ui| {
                draw(shown, ui, with, entry, &mut wish);
            });
            if let Some(is_seen) = drawn::has_keys(ui, drawn.response.rect) {
                layout.held = Some(index);
                is_sought |= !is_seen;
            }
            let actual = drawn.response.rect.height();
            if (actual - tall).abs() > 0.5 {
                layout.known.insert(entry.id(), actual);
                ui.ctx().request_repaint();
            }
        }
        let place = Rect::from_min_size(pos2(origin.x, origin.y + end), Vec2::new(width, 0.0));
        // Else its buttons are other ones, without the focus, once more messages are drawn.
        let id = ui.scope_id().with("now");
        let builder = UiBuilder::new().scope_id(id).max_rect(place);
        let tail = ui.scope_builder(builder, |ui| {
            layout.items.draw_rest(shown, ui, &mut asked);
            steps::reason(shown, ui, with, &mut asked);
            press = message_lines::now(shown, ui, with);
        });
        let tail = tail.response.rect.height();
        if (layout.tail - tail).abs() > 0.5 {
            layout.tail = tail;
            ui.ctx().request_repaint();
        }
    });
    let offset = scrolled;
    layout.offset = offset;
    let left = height - output.inner_rect.height() - offset;
    (layout.is_reading, layout.is_away) = (left > 1.0 || is_sought, left > AWAY);
    if layout.is_away {
        jump(shown, ui, with, layout, output.inner_rect);
    }
    let first = places.partition_point(|at| *at < offset);
    let first = first.min(entries.len() - 1);
    layout.anchor = Some((entries[first].id(), places[first] - offset));
    app.swap_chat_work();
    items::watch(app, &layout.items.subagents);
    if asked.opens() {
        // What was pressed stays where it is.
        layout.still = STILL;
    }
    asked.carry_out(app, ui, with);
    if let Some(ids) = unfold {
        layout.still = STILL;
        folds::turn(app, &ids);
    }
    if let Some(press) = press {
        press.carry_out(app);
    }
    if let Some(wish) = wish {
        grant(app, ui, with, layout, wish);
    }
    if is_asked_again {
        app.model.history.failure = None;
    }
    more && offset < top + 200.0
}

fn grant(app: &mut App, ui: &Ui, with: &Recipient, layout: &mut Heights, wish: Wish) {
    match wish {
        Wish::Way(id, way) => {
            let thread = app.model.sorted.thread(with);
            let mut entries = thread.iter().flat_map(|thread| &thread.entries);
            if let Some(entry) = entries.find(|entry| entry.id() == id).cloned() {
                app.go_way(with, &entry, way);
            }
        }
        Wish::Jump(id) => app.talk.seek = Some(id),
        Wish::Across(other, id) => {
            app.open(other);
            app.talk.seek = Some(id);
        }
        Wish::Go(goes) => painted::go(app, ui, goes),
        Wish::See(id, index) => app.view_message(with, id, index),
        Wish::Expand(id) => {
            if !app.talk.expanded.remove(&id) {
                app.talk.expanded.insert(id);
            }
            // What was opened stays where it is, also at the end.
            (layout.is_reading, _) = (true, layout.forget(id));
        }
        Wish::Save(file) => save(app, &file),
        Wish::Answer(ids, allow) => {
            let status = app.model.status.clone();
            let here = app.here();
            let open = status.iter().flat_map(|status| &status.approvals);
            for item in open.filter(|item| ids.contains(&item.id)) {
                if let Some(message) = threads::message(item) {
                    waiting::decide(app, &here, item, message, allow);
                }
            }
        }
    }
}
