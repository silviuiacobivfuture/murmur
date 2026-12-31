//! Rows whose height follows from what is in them, and signs that go on below.

use eframe::egui::{Align, Id, Label, Layout, Response, RichText, Ui, UiBuilder, vec2};

use super::{PADDING, Row, icon, leads, row};
use crate::theme::{self, Palette, Tone};

/// A row that leads somewhere, with a sign at its left.
pub struct Tall<'a> {
    pub id: Id,
    pub name: &'a str,
    pub glyph: Option<(&'a str, Tone)>,
    pub leads: bool,
}

/// Above and below the contents.
const SPACE: f32 = 8.0;

/// Its height is known from the frame before. If it was another one, the frame is drawn
/// again before it is shown.
pub fn tall_row(ui: &mut Ui, tall: &Tall<'_>, contents: impl FnOnce(&mut Ui)) -> Response {
    let known = tall.id.with("height");
    let least = if theme::is_small(ui) { 52.0 } else { 44.0 };
    let before: Option<f32> = ui.data(|data| data.get_temp(known));
    let height = before.unwrap_or(60.0);
    let mut inside = None;
    let line = Row {
        id: tall.id,
        height,
        selected: false,
        bleed: PADDING,
        name: tall.name,
    };
    let response = row(ui, &line, |ui| {
        if let Some((glyph, tone)) = tall.glyph {
            icon(ui, glyph, theme::ICON_LIST, tone);
        }
        let mut place = ui.available_rect_before_wrap();
        if tall.leads {
            place.max.x -= theme::ICON + 12.0;
        }
        place.min.y += SPACE;
        let down = Layout::top_down(Align::Min);
        let mut child = ui.new_child(UiBuilder::new().max_rect(place).layout(down));
        child.spacing_mut().item_spacing = vec2(8.0, 2.0);
        contents(&mut child);
        inside = Some(child.min_rect().height());
        if tall.leads {
            super::right(ui, leads);
        }
    });
    // What is out of sight was not laid out.
    if let Some(inside) = inside {
        let needed = (inside + 2.0 * SPACE).max(least).round();
        if before != Some(needed) {
            ui.data_mut(|data| data.insert_temp(known, needed));
            ui.ctx().request_discard("the height of a row");
        }
    }
    response
}

/// A sign with a word that may take several lines.
pub fn sign(ui: &mut Ui, glyph: &str, word: &str, tone: Tone) -> Response {
    let p = Palette::of(ui);
    let color = match tone {
        Tone::Warn | Tone::Bad => p.tone(tone),
        _ => p.soft,
    };
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        ui.vertical(|ui| {
            ui.set_width(theme::ICON_SMALL);
            ui.add_space(1.0);
            icon(ui, glyph, theme::ICON_SMALL, tone);
        });
        let words = RichText::new(word).font(theme::medium(theme::SMALL));
        ui.add(Label::new(words.color(color)).wrap())
    })
    .inner
}

/// Small text in the soft colour that may take several lines.
pub fn small(ui: &mut Ui, words: impl Into<String>) -> Response {
    let color = Palette::of(ui).soft;
    let words = RichText::new(words).font(theme::regular(theme::SMALL));
    ui.add(Label::new(words.color(color)).wrap())
}

/// The name of something, on at most two lines.
pub fn two_lines(ui: &mut Ui, words: &str) -> Response {
    let (font, color) = (theme::medium(theme::BODY), Palette::of(ui).text);
    two_lines_in(ui, words, font, color)
}

pub fn two_lines_in(
    ui: &mut Ui,
    words: &str,
    font: eframe::egui::FontId,
    color: eframe::egui::Color32,
) -> Response {
    let mut job = eframe::egui::text::LayoutJob::simple(
        words.to_owned(),
        font,
        color,
        ui.available_width(),
    );
    job.wrap.max_rows = 2;
    ui.add(Label::new(job).selectable(false))
}
