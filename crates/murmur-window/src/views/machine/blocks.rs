//! A field of blocks that are as large as their shares, for what fills a disk.

use eframe::egui::{
    Align2, Color32, CornerRadius, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2,
};
use murmur_proto::Part;

use super::{
    disk::Wish,
    parts::{below, can_open},
};
use crate::{
    text,
    theme::{self, Palette},
};

const HIGH: f32 = 300.0;
/// The largest parts, each with a tone of its own. One hue, and a darker tone is less.
const TONES: [f32; 8] = [0.52, 0.45, 0.39, 0.34, 0.29, 0.25, 0.21, 0.17];

/// Fills the field near to squares: a row takes more as long as that makes its worst
/// block better. The sizes come largest first.
fn lay_out(sizes: &[f64], field: Rect) -> Vec<Rect> {
    let all: f64 = sizes.iter().sum();
    let room = f64::from(field.width()) * f64::from(field.height());
    if all <= 0.0 || room <= 0.0 {
        return vec![Rect::from_min_size(field.min, vec2(0.0, 0.0)); sizes.len()];
    }
    let areas: Vec<f64> = sizes.iter().map(|size| size * room / all).collect();
    let mut rest = field;
    let mut places = Vec::new();
    while places.len() < areas.len() {
        let left = &areas[places.len()..];
        let side = f64::from(rest.width().min(rest.height())).max(0.001);
        let mut count = 1;
        while count < left.len() && worst(&left[..=count], side) <= worst(&left[..count], side) {
            count += 1;
        }
        let row = &left[..count];
        let thick = (row.iter().sum::<f64>() / side) as f32;
        let is_wide = rest.width() >= rest.height();
        let mut at = 0.0;
        for area in row {
            let long = (area / f64::from(thick.max(f32::MIN_POSITIVE))) as f32;
            let (corner, size) = match is_wide {
                true => (vec2(0.0, at), vec2(thick, long)),
                false => (vec2(at, 0.0), vec2(long, thick)),
            };
            places.push(Rect::from_min_size(rest.min + corner, size));
            at += long;
        }
        rest.min = match is_wide {
            true => pos2((rest.min.x + thick).min(rest.max.x), rest.min.y),
            false => pos2(rest.min.x, (rest.min.y + thick).min(rest.max.y)),
        };
    }
    places
}

/// How far the longest block of a row is from a square.
fn worst(row: &[f64], side: f64) -> f64 {
    let sum: f64 = row.iter().sum();
    let (first, last) = (row.first().copied(), row.last().copied());
    let (Some(most), Some(least)) = (first, last) else {
        return f64::INFINITY;
    };
    let square = side * side;
    (square * most / (sum * sum)).max(sum * sum / (square * least.max(f64::MIN_POSITIVE)))
}

pub(super) fn tone(p: &Palette, index: usize) -> Color32 {
    let share = TONES[index.min(TONES.len() - 1)];
    p.page.lerp_to_gamma(p.accent, share)
}

/// The picture of the parts. The list below has the same and is for the keyboard and
/// screen readers.
pub(super) fn picture(ui: &mut Ui, parts: &[&Part], all: u64, under: &[String]) -> Option<Wish> {
    let (field, _) = ui.allocate_exact_size(vec2(ui.available_width(), HIGH), Sense::hover());
    let p = Palette::of(ui);
    let parts: Vec<_> = parts.iter().filter(|part| part.size > all / 400).collect();
    let parts = &parts[..parts.len().min(40)];
    let rest = all.saturating_sub(parts.iter().map(|part| part.size).sum());
    let sizes = parts.iter().map(|part| part.size as f64);
    let sizes: Vec<_> = sizes
        .chain((rest > all / 400).then_some(rest as f64))
        .collect();
    let mut wish = None;
    for (index, place) in lay_out(&sizes, field).into_iter().enumerate() {
        let part = parts.get(index);
        let name = part.map_or("Smaller things".into(), |part| {
            text::one_line(&part.name, 80)
        });
        let size = text::size(part.map_or(rest, |part| part.size));
        let id = ui.scope_id().with(("block", index));
        let opens = part.filter(|part| can_open(part));
        let pressed = ui.interact(
            place,
            id,
            if opens.is_some() {
                Sense::CLICK
            } else {
                Sense::hover()
            },
        );
        let inner = place.shrink(1.0);
        let round = CornerRadius::same(4);
        let color = part.map_or(p.raised, |_| tone(&p, index));
        ui.painter().rect_filled(inner, round, color);
        if let Some(part) = part {
            inside(ui, part, inner, p.page.gamma_multiply(0.45));
        }
        if pressed.hovered() && opens.is_some() {
            let stroke = Stroke::new(2.0, p.text);
            ui.painter()
                .rect_stroke(inner, round, stroke, StrokeKind::Inside);
        }
        if inner.width() > 76.0 && inner.height() > 44.0 {
            let painter = ui.painter().with_clip_rect(inner.shrink2(vec2(6.0, 0.0)));
            let at = inner.min + vec2(8.0, 6.0);
            let first = Align2::LEFT_TOP;
            let end = painter.text(at, first, &name, theme::medium(theme::SMALL), p.text);
            let at = end.left_bottom();
            painter.text(at, first, &size, theme::regular(theme::SMALL), p.text);
        }
        let pressed = pressed.on_hover_text(format!("{name}, {size}"));
        if let Some(part) = opens.filter(|_| pressed.clicked()) {
            wish = Some(below(under, &part.name));
        }
    }
    wish
}

/// Says that there is more in a part, without words.
fn inside(ui: &Ui, part: &Part, place: Rect, color: Color32) {
    if place.width() < 90.0 || place.height() < 90.0 {
        return;
    }
    let sizes = part.parts.iter().map(|one| one.size);
    let mut sizes: Vec<_> = sizes.filter(|size| *size > part.size / 60).collect();
    if sizes.len() < 2 {
        return;
    }
    sizes.sort_unstable_by_key(|size| std::cmp::Reverse(*size));
    let rest = part.size.saturating_sub(sizes.iter().sum()).max(1);
    let sizes: Vec<_> = sizes
        .into_iter()
        .chain([rest])
        .map(|size| size as f64)
        .collect();
    for one in lay_out(&sizes, place) {
        let stroke = Stroke::new(1.0, color);
        ui.painter()
            .rect_stroke(one, CornerRadius::ZERO, stroke, StrokeKind::Inside);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_fill_the_field_and_are_as_large_as_their_shares() {
        let field = Rect::from_min_size(pos2(10.0, 20.0), vec2(600.0, 300.0));
        let sizes = [214.0, 118.0, 41.0, 23.0, 12.0, 8.0, 1.0];
        let all: f64 = sizes.iter().sum();
        let places = lay_out(&sizes, field);
        assert_eq!(places.len(), sizes.len());
        for (size, place) in sizes.iter().zip(&places) {
            let share = f64::from(place.area()) / f64::from(field.area());
            assert!((share - size / all).abs() < 0.001, "{size}: {share}");
            assert!(field.expand(0.1).contains_rect(*place), "{place:?}");
        }
        assert!(places[0].aspect_ratio() < 2.0 && places[0].aspect_ratio() > 0.5);
        for (index, one) in places.iter().enumerate() {
            let over = places[index + 1..].iter().map(|two| one.intersect(*two));
            assert!(
                over.into_iter()
                    .all(|both| both.width().min(both.height()) < 0.1)
            );
        }
    }

    #[test]
    fn nothing_has_no_size() {
        let field = Rect::from_min_size(pos2(0.0, 0.0), vec2(100.0, 100.0));
        assert!(lay_out(&[], field).is_empty());
        assert_eq!(lay_out(&[0.0, 0.0], field).len(), 2);
        assert_eq!(lay_out(&[5.0, 0.0], field).len(), 2);
    }
}
