//! How each own machine is, in words and with four lines for the last hour or day.

use eframe::egui::{
    Align, Layout, Pos2, Rect, Role, Sense, Shape, Stroke, Ui, WidgetInfo, pos2, vec2,
};
use murmur_proto::{LogLevel, LogLook, MachineLook, SignsGap, SignsPoint};

use crate::{
    app::App,
    icons,
    kit::{self, Button},
    logs::words::{self, Line, NOT_KNOWN},
    text,
    theme::{self, Palette, Tone},
};

const HIGH: f32 = 46.0;

pub(super) fn show(app: &mut App, ui: &mut Ui, look: &LogLook) {
    for (index, machine) in look.machines.iter().enumerate() {
        if index > 0 {
            ui.add_space(8.0);
            ui.separator();
            ui.add_space(4.0);
        }
        ui.push_id(machine.machine.as_str(), |ui| {
            one(app, ui, machine, look, index == 0);
        });
    }
}

fn is_here(app: &App, name: &murmur_core::Label) -> bool {
    let mut all = app.model.status.iter().flat_map(|status| &status.machines);
    all.any(|one| one.name == *name)
}

fn one(app: &mut App, ui: &mut Ui, machine: &MachineLook, look: &LogLook, is_this: bool) {
    let now = text::now();
    kit::controls(ui, |ui| {
        kit::heading(ui, machine.machine.as_str());
        if is_this {
            kit::faint(ui, "This machine");
        }
        if is_here(app, &machine.machine) {
            kit::right(ui, |ui| {
                let name = format!("Open {}", machine.machine);
                if ui.add(Button::new("Open").small().named(&name)).clicked() {
                    app.open_machine(&machine.machine);
                }
            });
        }
    });
    let sign = match (machine.away, machine.level) {
        (Some(_), LogLevel::Info) => (icons::WIFI_SLASH, Tone::Plain),
        (Some(_), _) => (icons::WIFI_SLASH, Tone::Bad),
        (None, LogLevel::Warning | LogLevel::Error) => (icons::WARNING, Tone::Warn),
        (None, _) => (icons::CHECK_CIRCLE, Tone::Good),
    };
    super::with_icon(ui, sign, |ui| {
        let since = machine.away.filter(|since| *since > 0);
        let since = since.map(|since| format!("Away since {}. ", words::time(since, now)));
        let words = format!("{}{}", since.unwrap_or_default(), machine.says);
        kit::sentence(ui, &words);
        if let Some(why) = &machine.why {
            kit::note(ui, format!("What to do: {}", why.next));
            for fact in &why.facts {
                kit::small(ui, format!("• {fact}"));
            }
        }
    });
    if machine.signs.is_some()
        && machine.is_old
        && let Some(at) = machine.at
    {
        let time = words::time(at, now);
        let words = format!("The values are its last signs, from {time}.");
        kit::text(ui, words, theme::regular(theme::SMALL), Some(Tone::Warn));
    }
    if machine.signs.is_none() && machine.points.is_empty() {
        kit::note(ui, "There are no values of this machine yet.");
    } else {
        let lines = Line::of(machine);
        let columns = if theme::is_small(ui) { 2 } else { 4 };
        for some in lines.chunks(columns) {
            ui.columns(columns, |places| {
                for (ui, line) in places.iter_mut().zip(some) {
                    small_line(ui, machine, *line, look);
                }
            });
        }
    }
    gap_lines(ui, &machine.gaps, look, now);
}

/// The marked times as words, for who does not see them.
fn gap_lines(ui: &mut Ui, gaps: &[SignsGap], look: &LogLook, now: u64) {
    for (word, is_away) in [("Away", true), ("Not known", false)] {
        let some = gaps.iter().filter(|gap| gap.away == is_away);
        let all: Vec<_> = some
            .map(|gap| {
                let end = match gap.until >= look.until {
                    true => "now".to_owned(),
                    false => words::time(gap.until, now),
                };
                format!("{} to {end}", words::time(gap.from, now))
            })
            .collect();
        if !all.is_empty() {
            kit::small(ui, format!("{word}: {}", all.join(", ")));
        }
    }
}

fn small_line(ui: &mut Ui, machine: &MachineLook, line: Line, look: &LogLook) {
    let signs = machine.signs.as_ref();
    let value = signs.and_then(|signs| line.now(signs));
    let is_high = value
        .zip(signs)
        .is_some_and(|(value, signs)| line.is_high(value, signs));
    let told: Vec<_> = machine
        .points
        .iter()
        .filter_map(|one| line.at(one))
        .collect();
    let word = value.map_or_else(|| NOT_KNOWN.to_owned(), |value| line.word(value));
    let name = match line {
        Line::Battery if value.is_none() && told.is_empty() => "Heat or battery",
        line => line.name(),
    };
    ui.spacing_mut().item_spacing.y = 4.0;
    kit::line(ui, 18.0, |ui| {
        kit::right(ui, |ui| {
            let font = theme::medium(theme::SMALL);
            kit::text(ui, &word, font, is_high.then_some(Tone::Warn));
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                kit::faint(ui, name)
            });
        });
    });
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), HIGH), Sense::hover());
    let says = match (told.iter().min(), told.iter().max()) {
        (Some(least), Some(most)) => format!(
            "{name}, {word}. Lowest {}, highest {}.",
            line.word(*least),
            line.word(*most)
        ),
        _ => format!("{name}, {word}"),
    };
    response.widget_info(|| WidgetInfo::labeled(Role::Image, true, &says));
    if !ui.is_rect_visible(rect) {
        return;
    }
    let p = Palette::of(ui);
    let time = (look.from, look.until.max(look.from + 1));
    for gap in &machine.gaps {
        let [left, right] = [gap.from, gap.until].map(|at| x_of(at, time, rect));
        let place = Rect::from_x_y_ranges(left..=right.max(left + 1.0), rect.y_range());
        let color = match gap.away {
            true => p.bad.gamma_multiply(0.2),
            false => p.raised,
        };
        ui.painter().rect_filled(place, 2.0, color);
    }
    let color = if is_high { p.warn } else { p.accent };
    for part in parts(&machine.points, &machine.gaps, |one| line.at(one)) {
        let places: Vec<Pos2> = part
            .into_iter()
            .map(|(at, value)| {
                let share = value.clamp(0, 1000) as f32 / 1000.0;
                let y = rect.bottom() - 2.0 - share * (HIGH - 4.0);
                pos2(x_of(at, time, rect), y)
            })
            .collect();
        match places.as_slice() {
            // One value alone would not be seen as a line.
            [only] => drop(ui.painter().circle_filled(*only, 1.5, color)),
            _ => drop(
                ui.painter()
                    .add(Shape::line(places, Stroke::new(2.0, color))),
            ),
        }
    }
}

fn x_of(at: u64, (from, until): (u64, u64), rect: Rect) -> f32 {
    let share = at.saturating_sub(from) as f64 / (until - from) as f64;
    rect.left() + rect.width() * share.min(1.0) as f32
}

/// The parts of a line between the times without signs.
fn parts(
    points: &[SignsPoint],
    gaps: &[SignsGap],
    value: impl Fn(&SignsPoint) -> Option<i32>,
) -> Vec<Vec<(u64, i32)>> {
    let mut parts = vec![Vec::new()];
    let mut last: Option<u64> = None;
    for point in points {
        let is_cut = last.is_some_and(|last| {
            let mut all = gaps.iter();
            all.any(|gap| gap.from >= last && gap.until <= point.at)
        });
        let value = value(point);
        if is_cut || value.is_none() {
            parts.push(Vec::new());
        }
        if let (Some(value), Some(part)) = (value, parts.last_mut()) {
            part.push((point.at, value));
        }
        last = Some(point.at);
    }
    parts.retain(|part| !part.is_empty());
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_broken_where_nothing_is_known() {
        let point = |at, heat| SignsPoint {
            at,
            heat,
            ..SignsPoint::default()
        };
        let points = [
            point(1, Some(1)),
            point(2, Some(2)),
            point(9, Some(3)),
            point(10, None),
            point(11, Some(4)),
        ];
        let gap = SignsGap {
            from: 2,
            until: 9,
            away: true,
        };
        let found = parts(&points, &[gap], |one| one.heat);
        assert_eq!(found, [vec![(1, 1), (2, 2)], vec![(9, 3)], vec![(11, 4)]]);
    }
}
