//! Paints whose something is, see `crate::looks`. Nothing else uses these colours.

use eframe::egui::{
    CornerRadius, FontId, Rect, Response, Role, Sense, Shape, Stroke, StrokeKind, Ui, WidgetInfo,
    pos2, vec2,
};

use super::whose::{self, cut};
use crate::{
    icons,
    looks::{Who, Whose},
    theme::{self, Palette},
    whose::Named,
};

/// How wide the mark at the edge of words and of lines in lists is.
const EDGE: f32 = 3.0;
/// The sign of somebody inside other words.
const SIGN: f32 = 14.0;
/// Between a sign and its name.
const NEAR: f32 = 4.0;
/// How much of the colour is in the ground behind words.
const TONE: f32 = 0.07;
/// How strong the ring around a field is.
const RING: f32 = 0.55;

pub fn who_icon(ui: &mut Ui, whose: Whose, size: f32) -> Response {
    super::icon_in(ui, whose.icon(), size, whose.color(&Palette::of(ui)))
}

/// A mark at the left edge of a line in a list.
pub fn who_bar(ui: &Ui, row: Rect, whose: Whose) {
    if whose.has_edge() {
        let size = vec2(EDGE, row.height() - 24.0);
        let bar = Rect::from_min_size(row.min + vec2(1.0, 12.0), size);
        let color = whose.color(&Palette::of(ui));
        ui.painter().rect_filled(bar, 2.0, color);
    }
}

/// The ground behind the words of somebody: a tone that is hardly there, and an edge,
/// which is at the right if they are the Human's own.
pub fn who_ground(ui: &Ui, words: Rect, whose: Whose, is_mine: bool) -> Shape {
    let p = Palette::of(ui);
    let color = whose.color(&p);
    let tone = p.page.lerp_to_gamma(color, TONE);
    let (near, far) = (theme::RADIUS / 2 + 1, theme::ROUND + 4);
    let (left, right) = if is_mine { (far, near) } else { (near, far) };
    let round = CornerRadius {
        nw: left,
        sw: left,
        ne: right,
        se: right,
    };
    // Of the form in the full colour, the one above it leaves only the edge.
    let (edge, inner) = match is_mine {
        true => (
            words.with_min_x(words.right() - 4.0 * EDGE),
            words.with_max_x(words.right() - EDGE),
        ),
        false => (
            words.with_max_x(words.left() + 4.0 * EDGE),
            words.with_min_x(words.left() + EDGE),
        ),
    };
    Shape::Vec(vec![
        Shape::rect_filled(edge, near, color),
        Shape::rect_filled(inner, round, tone),
    ])
}

/// The thin ring around the field for a message to somebody.
pub fn who_ring(ui: &Ui, field: Rect, radius: impl Into<CornerRadius>, whose: Whose) {
    let color = whose.color(&Palette::of(ui)).gamma_multiply(RING);
    let painter = ui.painter();
    painter.rect_stroke(field, radius, Stroke::new(1.0, color), StrokeKind::Inside);
}

/// A name inside other words, such as the one that a message goes to.
pub fn who_mark(ui: &mut Ui, whose: Whose, name: &str) -> Response {
    let color = whose.color(&Palette::of(ui));
    let icon = cut(ui, whose.icon(), &theme::icon(SIGN), color, f32::INFINITY);
    let sign = icon.size().x + NEAR;
    let font = theme::medium(theme::SMALL);
    let words = cut(ui, name, &font, color, ui.available_width() - sign);
    let size = vec2(sign + words.size().x, 20.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, name));
    let middle = |height: f32| rect.center().y - height / 2.0;
    let at = pos2(rect.left(), middle(icon.size().y));
    ui.painter().galley(at, icon, color);
    let at = pos2(rect.left() + sign, middle(words.size().y));
    ui.painter().galley(at, words, color);
    response
}

/// The person that an agent belongs to, if that is not this Human.
pub fn owner_mark(ui: &mut Ui, who: &Who) {
    if let Some(person) = &who.person {
        let most = ui.available_width();
        ui.scope(|ui| {
            ui.set_max_width(most.max(40.0));
            who_mark(ui, Whose::Guest, person).on_hover_text(format!("It belongs to {person}"));
        });
    }
}

/// An agent with its sign, its name in its colour, its machine, and its owner.
pub fn who_name(ui: &mut Ui, who: &Who, named: &Named, font: FontId, after: &str) -> Response {
    let is_large = font.size > theme::HEADING;
    let size = if is_large {
        theme::ICON_LIST
    } else {
        theme::ICON
    };
    who_icon(ui, who.whose, size);
    let color = who.whose.color(&Palette::of(ui));
    let owner = who.person.as_ref().map_or(0.0, |person| {
        let wide = super::badge_width(ui, icons::USER, person);
        wide.min(ui.available_width() * 0.4) + ui.spacing().item_spacing.x
    });
    let most = (ui.available_width() - owner).max(40.0);
    let shown = ui.scope(|ui| {
        ui.set_max_width(most);
        whose::name_in(ui, named, font, after, color)
    });
    owner_mark(ui, who);
    shown.inner
}
