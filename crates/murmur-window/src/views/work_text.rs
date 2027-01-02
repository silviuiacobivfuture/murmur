//! The text of one entry, however long it is, or what stands in for it.

use std::sync::Arc;

use eframe::egui::{
    Align, Color32, FontFamily, FontId, Label, Layout, Rect, RichText, ScrollArea, Ui, Vec2,
};
use murmur_proto::WorkKind;

use super::{
    painted,
    work_entry::Wish,
    work_lines::{At, secret},
};
use crate::{
    app::App,
    herdr::{entry::ink, look},
    icons,
    kit::{self, Button},
    text::{self, one_line},
    theme::{self, Tone},
    work::track::{MAX_PARTS, Piece},
};

/// The most that an input or a result takes up. All of it can be scrolled to.
pub const TALLEST: f32 = 340.0;
/// Longer texts are laid out in parts of about this size.
const CHUNK: usize = 8 * 1024;

/// The text of an entry, with what is needed to see all of it.
pub fn entry(
    app: &App,
    ui: &mut Ui,
    at: &At,
    piece: &Piece,
    color: Color32,
    wish: &mut Option<Wish>,
) {
    let entry = &piece.entry;
    if piece.is_picture {
        let name = match one_line(&entry.name, 60) {
            name if name.is_empty() => "Picture".to_owned(),
            name => name,
        };
        ui.horizontal(|ui| {
            kit::icon(ui, icons::FILE, theme::ICON, Tone::Plain);
            let size = text::size(entry.size);
            kit::note(ui, format!("{name}, {size}. It is not shown here."));
        });
        return;
    }
    let hidden = secret(piece);
    if entry.sensitive && !app.work.opened.contains(&hidden) {
        kit::small_controls(ui, |ui| {
            kit::icon(ui, icons::LOCK, theme::ICON, Tone::Warn);
            kit::right(ui, |ui| {
                let tip = "murmur cannot recognise every secret. Others may be visible.";
                if ui.add(Button::new("Show").small().tip(tip)).clicked() {
                    *wish = Some(Wish::Toggle(hidden));
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    let why = "Hidden, because something in it looks like a password or token.";
                    kit::note(ui, why);
                });
            });
        });
        return;
    }
    if entry.text.trim().is_empty() {
        kit::note(ui, "Nothing.");
        return;
    }
    if matches!(entry.kind, WorkKind::Tool | WorkKind::Result) {
        kit::well(ui, |ui| {
            ScrollArea::vertical()
                .id_salt("text")
                .max_height(TALLEST - 16.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    long(ui, &entry.text, FontId::monospace(theme::SMALL), color);
                });
        });
    } else if entry.kind != WorkKind::Thinking && entry.text.len() <= CHUNK {
        // As in a conversation: marks for code and lists are drawn, not shown.
        if let Some(goes) = painted::show(app, ui, &entry.text, "") {
            *wish = Some(Wish::Go(goes));
        }
    } else {
        long(ui, &entry.text, theme::regular(theme::BODY), color);
    }
    if let Some(broken) = &piece.broken {
        kit::note(ui, format!("The rest was not loaded: {broken}"));
    }
    if !entry.is_cut {
        return;
    }
    let size = text::size(entry.size);
    if piece.parts >= MAX_PARTS {
        kit::note(
            ui,
            format!("It has {size}, which is too long for this window."),
        );
        return;
    }
    let label = match piece.is_busy {
        true => "Loading".to_owned(),
        false => format!("Show more of {size}"),
    };
    let busy = piece.is_busy.then_some("It is being loaded");
    let more = Button::new(&label).small();
    if ui.add(more.blocked(app.model.blocked().or(busy))).clicked() {
        *wish = Some(Wish::More(at.track.clone(), piece.key.clone()));
    }
}

/// A text of any length. Of a long one, only the visible parts are laid out
/// once their heights are known.
fn long(ui: &mut Ui, text: &str, font: FontId, color: Color32) {
    let is_inked = look::is_on(ui) && font == theme::regular(theme::BODY);
    let part = |ui: &mut Ui, text: &str| {
        if is_inked {
            let text = ink(ui, text, color);
            return ui
                .add(Label::new(text).wrap().selectable(true))
                .rect
                .height();
        }
        let line = match font.family {
            FontFamily::Monospace => theme::MONO_LINE,
            _ => theme::LINE,
        };
        let text = RichText::new(text).font(font.clone()).color(color);
        let text = text.line_height(Some(line));
        ui.add(Label::new(text).wrap().selectable(true))
            .rect
            .height()
    };
    if text.len() <= 2 * CHUNK {
        part(ui, text);
        return;
    }
    ui.spacing_mut().item_spacing.y = 0.0;
    let width = ui.available_width();
    let id = ui.scope_id().with(("heights", width as u32, text.len()));
    let known: Option<Arc<[f32]>> = ui.data(|data| data.get_temp(id));
    let mut heights = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        let end = rest.floor_char_boundary(CHUNK);
        let line = rest[..end].rfind('\n').filter(|_| end < rest.len());
        let (chunk, next) = match line {
            Some(line) => (&rest[..line], &rest[line + 1..]),
            None => rest.split_at(end),
        };
        rest = next;
        let height = known.as_ref().and_then(|known| known.get(heights.len()));
        let place = Rect::from_min_size(
            ui.cursor().min,
            Vec2::new(width, height.map_or(0.0, |h| *h)),
        );
        match height {
            Some(height) if !ui.is_rect_visible(place) => {
                ui.allocate_space(Vec2::new(width, *height));
                heights.push(*height);
            }
            _ => heights.push(part(ui, chunk)),
        }
    }
    if known.is_none() {
        ui.data_mut(|data| data.insert_temp::<Arc<[f32]>>(id, heights.into()));
    }
}
