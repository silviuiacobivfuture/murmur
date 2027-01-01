//! One value over time, with one axis. The pointer, a finger and the arrow keys read
//! what it was at each moment.

use eframe::egui::{
    Align, Color32, EventFilter, Key, Layout, Mesh, Pos2, Rect, Sense, Shape, Stroke, Ui,
    WidgetInfo, epaint::PathShape, pos2, vec2,
};
use jiff::{Timestamp, tz::TimeZone};
use murmur_proto::{Live, Point};

use crate::{
    kit::{self, segmented},
    machines::{Gauges, Span, values::Metric},
    theme::{self, Palette, Tone},
};

const MINUTE: u64 = 60_000;
const HOUR: u64 = 60 * MINUTE;

/// What the graph shows, and the moment that is read.
#[derive(Clone, Copy)]
pub(super) struct Look {
    pub metric: Metric,
    pub span: Span,
    pub chosen: Option<u64>,
}

/// A moment with its value, and a second one.
type Seen = (u64, f64, Option<f64>);

fn time(millis: u64, format: &str) -> String {
    let time = i64::try_from(millis).map(Timestamp::from_millisecond);
    let Ok(Ok(time)) = time else {
        return String::new();
    };
    let time = time.to_zoned_datetime(TimeZone::system());
    time.strftime(format).to_string()
}

pub(super) fn exact(millis: u64) -> String {
    time(millis, "%H:%M:%S")
}

fn high(ui: &Ui) -> f32 {
    if theme::is_small(ui) { 150.0 } else { 180.0 }
}

/// The value that is read, the graph and its ends.
fn field_height(ui: &Ui) -> f32 {
    24.0 + high(ui) + 18.0 + 2.0 * ui.spacing().item_spacing.y
}

/// How high all of it is for a value with one line.
pub(super) fn height(ui: &Ui) -> f32 {
    let space = ui.spacing().item_spacing.y;
    let head = match theme::is_small(ui) {
        true => 18.0 + space + theme::control(ui),
        false => theme::control(ui),
    };
    head + space + field_height(ui)
}

pub(super) fn show(ui: &mut Ui, (live, known): (&Live, &Gauges), is_old: bool, look: &mut Look) {
    let metric = look.metric;
    let name = metric.name(Some(live));
    let choose = |ui: &mut Ui, look: &mut Look| {
        let spans = [(Span::Day, "Last day"), (Span::Minutes, "Last minutes")];
        if let Some(span) = segmented(ui, &spans, Some(look.span)) {
            (look.span, look.chosen) = (span, None);
        }
    };
    let has_history = metric != Metric::Battery;
    if theme::is_small(ui) {
        super::title(ui, name);
        if has_history {
            choose(ui, look);
        }
    } else {
        kit::controls(ui, |ui| {
            let left = vec2(ui.available_width() - 224.0, theme::CONTROL);
            ui.allocate_ui_with_layout(left, Layout::left_to_right(Align::Center), |ui| {
                ui.set_width(left.x);
                super::title(ui, name);
            });
            if has_history {
                choose(ui, look);
            }
        });
    }
    if !has_history {
        kit::note(ui, "murmur keeps no history of this value.");
        return;
    }
    let is_day = look.span == Span::Day;
    let points: &[Point] = match is_day {
        true => known.points.as_deref().unwrap_or_default(),
        false => &known.samples,
    };
    let told = points.iter().filter_map(|point| {
        let (first, second) = metric.at(point)?;
        Some((point.at, first, second))
    });
    let mut seen: Vec<Seen> = told.collect();
    let (Some(first), Some(last)) = (seen.first().copied(), seen.last().copied()) else {
        let now = metric.now(live, known);
        let height = field_height(ui);
        kit::held(ui, height, |ui| {
            if now.is_missing {
                kit::note(ui, &now.about);
            } else if is_day && known.points.is_none() {
                kit::loading(ui, "Asking the machine");
            } else {
                let words = "There is no history yet. murmur adds a value each minute.";
                kit::note(ui, words);
            }
        });
        return;
    };
    let to = last.0;
    let from = match is_day {
        true => first.0.min(to.saturating_sub(HOUR)),
        false => first
            .0
            .min(to.saturating_sub(MINUTE / 2))
            .max(to.saturating_sub(5 * MINUTE)),
    };
    seen.retain(|(at, ..)| *at >= from);
    let most = seen
        .iter()
        .map(|(_, one, other)| one.max(other.unwrap_or(0.0)));
    let top = metric.top(Some(live), most.fold(0.0, f64::max));
    let limit = metric.limit(known);
    let words = |(_, first, second): &Seen| match (metric.lines(), second) {
        (Some([one, other]), Some(second)) => format!(
            "{one} {}, {} {}",
            metric.word(*first),
            other.to_lowercase(),
            metric.word(*second)
        ),
        _ => metric.word(*first),
    };
    let clock = |at| time(at, if is_day { "%H:%M" } else { "%H:%M:%S" });
    let index = look
        .chosen
        .and_then(|at| seen.iter().position(|one| one.0 == at));
    let read = index.unwrap_or(seen.len() - 1);
    kit::line(ui, 24.0, |ui| {
        kit::text(ui, words(&seen[read]), theme::bold(theme::HEADING), None);
        let when = clock(seen[read].0);
        kit::faint(
            ui,
            if index.is_some() {
                when
            } else {
                format!("Now, {when}")
            },
        );
    });
    if let Some(names) = metric.lines() {
        legend(ui, names);
    }
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), high(ui)), Sense::hover());
    let id = ui.scope_id().with("graph reader");
    let response = ui.interact(rect, id, Sense::click_and_drag());
    let label = format!("{name} over time");
    response.widget_info(|| WidgetInfo::slider(true, read as f64, &label));
    let value = format!("{}: {}", clock(seen[read].0), words(&seen[read]));
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_value(value.as_str());
    });

    let field = Field {
        rect,
        from,
        to: to.max(from + 1),
        top,
        gap: if is_day { 4 * MINUTE } else { 15_000 },
    };
    field.draw(ui, &seen, limit.as_ref().map(|limit| limit.0), is_old);
    if let Some(index) = index {
        let x = field.place(seen[index].0, 0.0).x;
        let stroke = Stroke::new(1.0, Palette::of(ui).text);
        ui.painter().vline(x, rect.y_range(), stroke);
    }
    let pointer = response.hover_pos().or(response.interact_pointer_pos());
    if let Some(at) =
        pointer.filter(|_| response.hovered() || response.dragged() || response.clicked())
    {
        let share = f64::from(((at.x - rect.left()) / rect.width()).clamp(0.0, 1.0));
        let at = from + ((field.to - from) as f64 * share) as u64;
        let near = seen.iter().min_by_key(|one| one.0.abs_diff(at));
        look.chosen = near.map(|one| one.0);
    } else if response.has_focus() {
        look.chosen = Some(seen[stepped(ui, id, read, seen.len())].0);
    } else if ui.input(|input| input.pointer.hover_pos().is_some()) {
        look.chosen = None;
    }
    let around = response.clone().with_new_rect(rect.expand(4.0));
    kit::focus_ring(ui, &around, 4);
    ends(
        ui,
        [
            &clock(from),
            &format!("0 to {}", metric.word(top)),
            &clock(to),
        ],
    );
    if let Some((_, words)) = limit {
        kit::line(ui, 18.0, |ui| {
            mark(ui, Palette::of(ui).soft, true);
            kit::text(ui, words, theme::regular(theme::SMALL), Some(Tone::Plain));
        });
    }
}

fn stepped(ui: &Ui, id: eframe::egui::Id, now: usize, count: usize) -> usize {
    ui.memory_mut(|memory| {
        let filter = EventFilter {
            horizontal_arrows: true,
            ..EventFilter::default()
        };
        memory.set_focus_lock_filter(id, filter);
    });
    let last = count - 1;
    ui.input(|input| {
        let far = if input.modifiers.shift { 30 } else { 1 };
        let mut at = now;
        if input.key_pressed(Key::ArrowLeft) {
            at = at.saturating_sub(far);
        }
        if input.key_pressed(Key::ArrowRight) {
            at = (at + far).min(last);
        }
        if input.key_pressed(Key::Home) {
            at = 0;
        }
        if input.key_pressed(Key::End) {
            at = last;
        }
        at
    })
}

fn legend(ui: &mut Ui, names: [&str; 2]) {
    let p = Palette::of(ui);
    kit::line(ui, 18.0, |ui| {
        for (name, (color, is_dashed)) in names.iter().zip([(p.accent, false), (p.agent, true)]) {
            mark(ui, color, is_dashed);
            kit::text(ui, *name, theme::regular(theme::SMALL), Some(Tone::Plain));
            ui.add_space(8.0);
        }
    });
}

/// A piece of a line, before what it means.
fn mark(ui: &mut Ui, color: Color32, is_dashed: bool) {
    let (rect, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
    let ends = [rect.left_center(), rect.right_center()];
    let stroke = Stroke::new(2.0, color);
    if is_dashed {
        let line = Shape::dashed_line(&ends, stroke, 5.0, 4.0);
        ui.painter().extend(line);
    } else {
        ui.painter().line_segment(ends, stroke);
    }
}

/// Where the time begins and ends, and how high the axis goes between them.
fn ends(ui: &mut Ui, words: [&str; 3]) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 18.0), Sense::hover());
    let color = Palette::of(ui).soft;
    let all = [
        (rect.left_center(), eframe::egui::Align2::LEFT_CENTER),
        (rect.center(), eframe::egui::Align2::CENTER_CENTER),
        (rect.right_center(), eframe::egui::Align2::RIGHT_CENTER),
    ];
    for (word, (at, align)) in words.into_iter().zip(all) {
        let font = theme::regular(theme::SMALL);
        ui.painter().text(at, align, word, font, color);
    }
}

struct Field {
    rect: Rect,
    from: u64,
    to: u64,
    top: f64,
    /// Longer than this without a value, the machine was away.
    gap: u64,
}

impl Field {
    fn place(&self, at: u64, value: f64) -> Pos2 {
        let time = at.saturating_sub(self.from) as f64 / (self.to - self.from) as f64;
        let high = (value / self.top).clamp(0.0, 1.0);
        pos2(
            self.rect.left() + self.rect.width() * time as f32,
            self.rect.bottom() - self.rect.height() * high as f32,
        )
    }

    /// The line, broken where the machine was away.
    fn parts(&self, all: impl Iterator<Item = (u64, f64)>) -> Vec<Vec<Pos2>> {
        let mut parts: Vec<Vec<Pos2>> = Vec::new();
        let mut last = None;
        for (at, value) in all {
            let is_new = last.is_none_or(|last| at.saturating_sub(last) > self.gap);
            let place = self.place(at, value);
            match parts.last_mut().filter(|_| !is_new) {
                Some(part) => part.push(place),
                None => parts.push(vec![place]),
            }
            last = Some(at);
        }
        for part in &mut parts {
            // One value alone would not be seen.
            if part.len() == 1 {
                part.push(part[0] + vec2(1.0, 0.0));
            }
        }
        parts
    }

    fn draw(&self, ui: &Ui, seen: &[Seen], limit: Option<f64>, is_old: bool) {
        let p = Palette::of(ui);
        let painter = ui.painter();
        let color = if is_old { p.faint } else { p.accent };
        let first = self.parts(seen.iter().map(|one| (one.0, one.1)));
        for part in &first {
            painter.add(self.area(part, color.gamma_multiply(0.13)));
        }
        if let Some(limit) = limit {
            let y = self.place(self.from, limit).y;
            let ends = [pos2(self.rect.left(), y), pos2(self.rect.right(), y)];
            painter.extend(Shape::dashed_line(
                &ends,
                Stroke::new(1.5, p.soft),
                3.0,
                5.0,
            ));
        }
        let second = seen.iter().filter_map(|one| Some((one.0, one.2?)));
        for part in self.parts(second) {
            let color = if is_old { p.faint } else { p.agent };
            painter.extend(Shape::dashed_line(&part, Stroke::new(2.0, color), 5.0, 4.0));
        }
        for part in first {
            let line = PathShape::line(part, Stroke::new(2.0, color));
            painter.add(Shape::Path(line));
        }
    }

    /// Between the line and the axis. It is not convex, so it is made of pieces.
    fn area(&self, line: &[Pos2], color: Color32) -> Shape {
        let mut mesh = Mesh::default();
        for (index, at) in line.iter().enumerate() {
            mesh.colored_vertex(*at, color);
            mesh.colored_vertex(pos2(at.x, self.rect.bottom()), color);
            if index > 0 {
                let here = 2 * index as u32;
                mesh.add_triangle(here - 2, here - 1, here);
                mesh.add_triangle(here - 1, here, here + 1);
            }
        }
        Shape::mesh(mesh)
    }
}
