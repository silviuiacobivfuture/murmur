//! The field for a message on a small window: one line as in any chat, with files at the
//! left, the text, and a round button to send it.

use eframe::egui::{Id, Margin, Rect, ScrollArea, Ui, UiBuilder, Vec2, pos2, vec2};
use murmur_core::Recipient;

use super::{composer, composer_head, names_offered, talk::Draft};
use crate::{
    app::App,
    kit,
    looks::Whose,
    theme::{self, Palette, Tone},
};

const GAP: f32 = 8.0;

pub struct Field<'a> {
    pub id: Id,
    pub hint: &'a str,
    /// Whose the one is that gets it.
    pub whose: Whose,
    pub focused: bool,
    pub resting: bool,
    /// Where the cursor goes, if a name was put into the text.
    pub cursor: Option<usize>,
}

#[derive(Default)]
pub struct Done {
    pub send: bool,
    pub stops_edit: bool,
}

pub fn show(app: &mut App, ui: &mut Ui, with: &Recipient, draft: &mut Draft, field: Field) -> Done {
    let mut done = Done::default();
    ui.spacing_mut().item_spacing.y = 4.0;
    composer_head::replying(app, ui, draft);
    done.stops_edit = composer_head::editing(ui, draft);
    let cursor = names_offered::show(ui, &mut app.talk.names, &mut draft.text).or(field.cursor);
    if let Some(cursor) = cursor {
        composer::place_cursor(ui, field.id, cursor);
    }
    composer::files(app, ui, draft, with);
    if !field.resting && draft.edit.is_none() {
        composer::permission(ui, &mut draft.ask_each);
    }
    let (line, tone) = composer::explain(app, with);
    if tone == Tone::Warn && !field.resting {
        kit::text(ui, line, theme::regular(theme::SMALL), Some(tone));
    }
    let [left, right] = pill(ui, field.focused, true, field.whose, |ui| {
        composer::write(app, ui, (field.id, field.hint, 1, field.whose), draft);
    });
    beside(ui, left, |ui| composer::attach(app, ui, with, draft));
    done.send = beside(ui, right, |ui| composer::send_button(app, ui, with, draft));
    done
}

/// A round field for a text, with room for a button at its right, and one at its left if
/// that is wanted. Returns their places.
pub fn pill(
    ui: &mut Ui,
    focused: bool,
    has_left: bool,
    whose: Whose,
    text: impl FnOnce(&mut Ui),
) -> [Rect; 2] {
    let size = Vec2::splat(theme::control(ui));
    let all = ui.available_rect_before_wrap();
    let mut middle = all;
    if has_left {
        middle.min.x += size.x + GAP;
    }
    middle.max.x -= size.x + GAP;
    let shown = ui.scope_builder(UiBuilder::new().max_rect(middle), |ui| {
        let round = (size.y / 2.0) as u8;
        let entry = kit::entry(ui, focused).corner_radius(round);
        // Asked for before, since the fonts are locked while they answer.
        let font = theme::regular(theme::written(ui));
        let inside = ui.fonts_mut(|fonts| fonts.row_height(&font));
        let above = ((size.y - inside) / 2.0).floor() as i8;
        let entry = entry.fill(Palette::of(ui).card);
        let entry = entry.inner_margin(Margin::symmetric(16, above));
        let shown = entry.show(ui, |ui| {
            ui.set_width(ui.available_width());
            let area = ScrollArea::vertical().max_height(composer::TALLEST);
            area.show(ui, text);
        });
        if !focused {
            kit::who_ring(ui, shown.response.rect, round, whose);
        }
        shown.response.rect
    });
    let bottom = shown.inner.bottom();
    let height = vec2(all.width(), bottom - all.top());
    ui.advance_cursor_after_rect(Rect::from_min_size(all.min, height));
    [all.left(), all.right() - size.x]
        .map(|left| Rect::from_min_size(pos2(left, bottom - size.y), size))
}

/// Draws a button at one of these places.
pub fn beside<R>(ui: &mut Ui, place: Rect, button: impl FnOnce(&mut Ui) -> R) -> R {
    let place = UiBuilder::new().max_rect(place);
    ui.scope_builder(place, button).inner
}
