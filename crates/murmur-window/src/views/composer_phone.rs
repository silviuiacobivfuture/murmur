//! The field for a message on a small window: one line as in any chat, with files at the
//! left, the text, and a round button to send it.

use eframe::egui::{Id, Margin, Rect, ScrollArea, Ui, UiBuilder, Vec2, pos2, vec2};
use murmur_core::Recipient;

use super::{composer, names_offered, talk::Draft};
use crate::{
    app::App,
    kit,
    theme::{self, Palette, Tone},
};

const GAP: f32 = 8.0;

pub struct Field<'a> {
    pub id: Id,
    pub hint: &'a str,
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
    composer::replying(ui, draft);
    done.stops_edit = composer::editing(ui, draft);
    let cursor = names_offered::show(ui, &mut app.talk.names, &mut draft.text).or(field.cursor);
    if let Some(cursor) = cursor {
        composer::place_cursor(ui, field.id, cursor);
    }
    composer::files(ui, &mut draft.files);
    if !field.resting && draft.edit.is_none() {
        composer::permission(ui, &mut draft.ask_each);
    }
    let (line, tone) = composer::explain(app, with);
    if tone == Tone::Warn && !field.resting {
        kit::text(ui, line, theme::regular(theme::SMALL), Some(tone));
    }
    let size = Vec2::splat(theme::control(ui));
    let all = ui.available_rect_before_wrap();
    let mut middle = all;
    middle.min.x += size.x + GAP;
    middle.max.x -= size.x + GAP;
    let pill = ui
        .scope_builder(UiBuilder::new().max_rect(middle), |ui| {
            let round = (size.y / 2.0) as u8;
            let entry = kit::entry(ui, field.focused).corner_radius(round);
            // Asked for before, since the fonts are locked while they answer.
            let font = theme::regular(theme::written(ui));
            let inside = ui.fonts_mut(|fonts| fonts.row_height(&font));
            let above = ((size.y - inside) / 2.0).floor() as i8;
            let entry = entry.fill(Palette::of(ui).card);
            let shown = entry
                .inner_margin(Margin::symmetric(16, above))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ScrollArea::vertical()
                        .max_height(composer::TALLEST)
                        .show(ui, |ui| {
                            let field = (field.id, field.hint, 1);
                            composer::write(app, ui, field, draft);
                        });
                });
            shown.response.rect
        })
        .inner;
    let beside = |ui: &mut Ui, left: f32, contents: &mut dyn FnMut(&mut Ui)| {
        let place = Rect::from_min_size(pos2(left, pill.bottom() - size.y), size);
        ui.scope_builder(UiBuilder::new().max_rect(place), |ui| contents(ui));
    };
    beside(ui, all.left(), &mut |ui| {
        composer::attach(app, ui, with, draft)
    });
    beside(ui, all.right() - size.x, &mut |ui| {
        done.send = composer::send_button(app, ui, with, draft);
    });
    ui.advance_cursor_after_rect(Rect::from_min_size(
        all.min,
        vec2(all.width(), pill.bottom() - all.top()),
    ));
    done
}
