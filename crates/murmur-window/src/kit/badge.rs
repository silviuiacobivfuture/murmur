use eframe::egui::{
    self, Color32, CornerRadius, Pos2, Response, Role, Sense, Ui, Vec2, WidgetInfo,
};

use crate::{
    icons,
    theme::{self, Actor, Palette, Tone},
};

/// An icon and a word, so that a state never depends on its colour. It is quiet,
/// unless it needs the Human.
pub fn badge(ui: &mut Ui, glyph: &str, word: &str, tone: Tone) -> Response {
    let p = Palette::of(ui);
    let color = match tone {
        Tone::Warn | Tone::Bad => p.tone(tone),
        _ => p.soft,
    };
    draw(ui, glyph, word, [p.tone(tone), color])
}

/// How much room it takes, for what has to leave it some.
pub fn badge_width(ui: &Ui, glyph: &str, word: &str) -> f32 {
    let wide = |text: &str, font| {
        let galley = ui
            .painter()
            .layout_no_wrap(text.into(), font, Color32::WHITE);
        galley.size().x
    };
    wide(glyph, theme::icon(theme::ICON)) + 5.0 + wide(word, theme::medium(theme::SMALL))
}

/// The crown of the lead, which nobody else has.
pub fn lead_badge(ui: &mut Ui, word: &str) -> Response {
    let p = Palette::of(ui);
    draw(ui, icons::CROWN, word, [p.lead, p.lead])
}

/// Says whose something is, in the colour of other Humans.
pub fn guest_badge(ui: &mut Ui, name: &str) -> Response {
    let color = Palette::of(ui).actor(Actor::Guest);
    draw(ui, icons::USER, name, [color; 2])
}

fn draw(ui: &mut Ui, glyph: &str, word: &str, [mark, color]: [Color32; 2]) -> Response {
    let painter = ui.painter();
    let icon = painter.layout_no_wrap(glyph.into(), theme::icon(theme::ICON), mark);
    let word = painter.layout_no_wrap(word.into(), theme::medium(theme::SMALL), color);
    let gap = if word.is_empty() { 0.0 } else { 5.0 };
    let width = icon.size().x + word.size().x + gap;
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 20.0), Sense::hover());
    let name = word.text().to_owned();
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, &name));
    let painter = ui.painter();
    let middle = |height: f32| rect.center().y - height / 2.0;
    let word_left = rect.left() + icon.size().x + gap;
    painter.galley(egui::pos2(rect.left(), middle(icon.size().y)), icon, mark);
    painter.galley(egui::pos2(word_left, middle(word.size().y)), word, color);
    response
}

/// A number in a line, in the colours of what it counts.
pub fn count(ui: &mut Ui, count: &str, color: Color32, fill: Color32) {
    let galley = ui
        .painter()
        .layout_no_wrap(count.to_owned(), theme::bold(theme::SMALL), color);
    let size = Vec2::new((galley.size().x + 12.0).max(20.0), 20.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same(10), fill);
    ui.painter()
        .galley(rect.center() - galley.size() / 2.0, galley, color);
}

const KEY: f32 = theme::SMALL;
const KEY_HEIGHT: f32 = 22.0;

/// How much room a key takes.
pub fn key_size(ui: &Ui, key: &str) -> Vec2 {
    let font = theme::medium(KEY);
    let word = ui
        .painter()
        .layout_no_wrap(key.to_owned(), font, Color32::WHITE);
    Vec2::new((word.size().x + 14.0).max(22.0), KEY_HEIGHT)
}

/// A key without its cap, where it is only a reminder. `at` is the middle of
/// its left side.
pub fn key_word(ui: &Ui, at: Pos2, key: &str, color: Color32) {
    let middle = at + Vec2::new(key_size(ui, key).x / 2.0, 0.0);
    let center = egui::Align2::CENTER_CENTER;
    ui.painter()
        .text(middle, center, key, theme::medium(KEY), color);
}

/// Keys to press, such as "Ctrl+K". Those apart by a space do the same.
pub fn keys(ui: &mut Ui, keys: &str) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for key in keys.split(' ') {
            cap(ui, key);
        }
    });
}

/// How wide `keys` draws them.
pub fn keys_width(ui: &Ui, keys: &str) -> f32 {
    let each = keys.split(' ').map(|key| key_size(ui, key).x + 4.0);
    each.sum::<f32>() - 4.0
}

fn cap(ui: &mut Ui, key: &str) {
    let p = Palette::of(ui);
    let size = key_size(ui, key);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, key));
    let radius = CornerRadius::same(6);
    let painter = ui.painter();
    painter.rect_filled(rect, radius, super::button::raised(ui));
    key_word(ui, rect.left_center(), key, p.text);
}
