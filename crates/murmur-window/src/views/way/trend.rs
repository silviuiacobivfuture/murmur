//! How it goes: what was finished on each of the last days, and four honest numbers about
//! the work. All are about tasks, and none about an agent. And one line for each project.

use std::sync::Arc;

use eframe::egui::{
    Align2, Color32, CornerRadius, Id, Rect, Role, Sense, Ui, Vec2, WidgetInfo, pos2, vec2,
};
use murmur_proto::{Preset, ProjectFlow, Stage, Trend};

use super::APART;
use crate::{
    app::App,
    board::Part,
    icons,
    kit::{self, Tall},
    text::{self, one_line, plural},
    theme::{self, Palette, Tone},
};

const DAY: u64 = 86_400_000;
/// How high the tallest bar is, with its number above.
const BARS: f32 = 96.0;
const TALLEST: f32 = 72.0;
const CHART: f32 = 420.0;

pub fn show(ui: &mut Ui, flow: &ProjectFlow) {
    kit::section_title(ui, "How it goes", |_| {});
    let Some(trend) = &flow.trend else {
        kit::note(
            ui,
            "Too few tasks were finished to say anything true. After five you see here how long \
             work takes, and how much of it waits for you.",
        );
        ui.add_space(APART);
        return;
    };
    let all = ui.available_width();
    if theme::is_narrow(ui.ctx()) {
        chart(ui, trend);
        ui.add_space(8.0);
        numbers(ui, trend);
    } else {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 32.0;
            for (width, is_chart) in [(CHART, true), (all - CHART - 32.0, false)] {
                ui.allocate_ui(vec2(width, 0.0), |ui| {
                    ui.set_width(width);
                    ui.vertical(|ui| match is_chart {
                        true => chart(ui, trend),
                        false => numbers(ui, trend),
                    });
                });
            }
        });
    }
    let words = "Half of the tasks took less than these times, and half took more.";
    kit::small(ui, words);
    ui.add_space(APART);
}

fn day_of(index: usize, count: usize, now: u64) -> String {
    let before = (count - 1).saturating_sub(index) as u64;
    match before {
        0 => "the last 24 hours".into(),
        _ => text::day(now.saturating_sub(before * DAY)),
    }
}

fn chart(ui: &mut Ui, trend: &Trend) {
    let done = &trend.done;
    let sum = plural(done.iter().sum::<usize>() as u64, "task", "tasks");
    let title = format!("{sum} done in {} days", done.len());
    kit::text(ui, title, theme::medium(theme::BODY), None);
    let (now, p) = (text::now(), Palette::of(ui));
    let most = done.iter().copied().max().unwrap_or(0).max(1);
    let size = vec2(ui.available_width().min(CHART), BARS);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    let said = done.iter().enumerate().filter(|(_, count)| **count > 0);
    let said: Vec<_> = said
        .map(|(index, count)| format!("{}: {count}", day_of(index, done.len(), now)))
        .collect();
    let said = match said.is_empty() {
        true => "None".into(),
        false => said.join(", "),
    };
    let name = format!("Tasks done for each day. {said}");
    response.widget_info(|| WidgetInfo::labeled(Role::Image, true, &name));
    let step = rect.width() / done.len().max(1) as f32;
    let first_tallest = done.iter().position(|count| *count == most);
    let over = response.hover_pos();
    for (index, count) in done.iter().enumerate() {
        let left = rect.left() + step * index as f32;
        let column = Rect::from_min_size(pos2(left, rect.top()), vec2(step, rect.height()));
        let tall = match count {
            0 => 2.0,
            _ => (*count as f32 / most as f32 * TALLEST).max(8.0),
        };
        let wide = (step - 2.0).min(18.0);
        let bar = Rect::from_min_max(
            pos2(column.center().x - wide / 2.0, rect.bottom() - tall),
            pos2(column.center().x + wide / 2.0, rect.bottom()),
        );
        let round = CornerRadius {
            nw: 4,
            ne: 4,
            ..CornerRadius::ZERO
        };
        let (color, round) = match count {
            0 => (p.selected, CornerRadius::ZERO),
            _ => (p.good, round),
        };
        ui.painter().rect_filled(bar, round, color);
        if *count > 0 && first_tallest == Some(index) {
            let above = bar.center_top() - vec2(0.0, 3.0);
            let font = theme::medium(theme::SMALL);
            let align = Align2::CENTER_BOTTOM;
            ui.painter().text(above, align, count, font, p.text);
        }
        if over.is_some_and(|at| column.contains(at)) {
            let tasks = plural(*count as u64, "task", "tasks");
            let tip = format!("{tasks}, {}", day_of(index, done.len(), now));
            response.clone().on_hover_text_at_pointer(tip);
        }
    }
    let line = (1.0, p.line);
    ui.painter().hline(rect.x_range(), rect.bottom(), line);
    let (below, _) = ui.allocate_exact_size(vec2(rect.width(), 18.0), Sense::hover());
    let small = theme::regular(theme::SMALL);
    let first = day_of(0, done.len(), now);
    let painter = ui.painter();
    painter.text(
        below.left_center(),
        Align2::LEFT_CENTER,
        first,
        small.clone(),
        p.soft,
    );
    painter.text(
        below.right_center(),
        Align2::RIGHT_CENTER,
        "Now",
        small,
        p.soft,
    );
}

/// How long something takes.
pub fn lasts(millis: u64) -> String {
    text::span(0, millis)
}

fn numbers(ui: &mut Ui, trend: &Trend) {
    let back = match trend.came_back {
        1 => "task was done and had to be opened again",
        _ => "tasks were done and had to be opened again",
    };
    let first = trend.first_try_percent;
    let facts = [
        trend
            .median_ms
            .map(|time| (lasts(time), "from the first work until a task is done")),
        trend
            .you_ms
            .map(|time| (lasts(time), "of it a task waits for you")),
        first.map(|percent| {
            (
                format!("{percent} of 100"),
                "pass the review at the first try",
            )
        }),
        Some((trend.came_back.to_string(), back)),
    ];
    let facts: Vec<_> = facts.into_iter().flatten().collect();
    let width = (ui.available_width() - 24.0) / 2.0;
    for pair in facts.chunks(2) {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 24.0;
            for (value, about) in pair {
                ui.allocate_ui(Vec2::new(width, 0.0), |ui| {
                    ui.vertical(|ui| {
                        ui.set_width(width);
                        ui.spacing_mut().item_spacing.y = 2.0;
                        kit::text(ui, value, theme::bold(theme::PAGE), None);
                        kit::small(ui, *about);
                    });
                });
            }
        });
        ui.add_space(8.0);
    }
}

fn color_of(p: &Palette, stage: Stage) -> Color32 {
    match stage {
        Stage::InWork => p.agent,
        Stage::Review => p.accent,
        Stage::You => p.warn,
        _ => p.faint,
    }
}

/// One line for each project, on the page with all tasks.
pub fn overview(app: &mut App, ui: &mut Ui) {
    if app.model.is_locked() {
        return;
    }
    app.read_flows();
    let Some(flows) = app.board.flows.known.as_ref().map(Arc::clone) else {
        return;
    };
    if flows.projects.is_empty() {
        return;
    }
    kit::section_title(ui, "Projects", |_| {});
    for flow in &flows.projects {
        line(app, ui, flow);
    }
    ui.add_space(APART);
}

fn line(app: &mut App, ui: &mut Ui, flow: &ProjectFlow) {
    let preset = flow.rules.preset;
    let shown = flow.stages.iter().filter(|one| {
        let is_open = !matches!(one.stage, Stage::Later | Stage::Done);
        one.count > 0 && is_open
    });
    let shown: Vec<_> = shown.map(|one| (one.stage, one.count)).collect();
    let word = |(stage, count): &(Stage, usize)| match stage {
        Stage::You => format!("{count} you finish"),
        other => format!("{count} {}", other.word().to_lowercase()),
    };
    let words = shown.iter().map(word).collect::<Vec<_>>();
    let said = match words.is_empty() {
        true => "No open tasks".to_owned(),
        false => words.join(", "),
    };
    let (yours, stuck) = (flow.for_you.len(), flow.stuck.len());
    let wait = match yours {
        0 => String::new(),
        _ => format!(", {yours} wait for you"),
    };
    let title = one_line(&flow.name, 60);
    let name = format!("Open {title}, checks {}, {said}{wait}", preset.word());
    let row = Tall {
        id: Id::unique(("project", &flow.project)),
        name: &name,
        glyph: None,
        leads: true,
    };
    let response = kit::tall_row(ui, &row, |ui| {
        ui.spacing_mut().item_spacing.y = 5.0;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
            kit::text(ui, &title, theme::medium(theme::BODY), None);
            let checks = match preset {
                Preset::Off => "Agents work free".into(),
                other => format!("Checks: {}", other.word()),
            };
            kit::faint(ui, format!("{} · {checks}", flow.project));
            if yours > 0 {
                let word = format!("Your turn: {yours}");
                kit::badge(ui, icons::HAND_PALM, &word, Tone::Warn);
            }
            if stuck > 0 {
                let word = format!("Stuck: {stuck}");
                kit::badge(ui, icons::WARNING, &word, Tone::Bad);
            }
        });
        bar(ui, &shown);
        if shown.is_empty() {
            kit::small(ui, said);
            return;
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(12.0, 0.0);
            for (one, word) in shown.iter().zip(&words) {
                key(ui, one.0, word);
            }
        });
    });
    if response.clicked() {
        app.show_project(&flow.project, Part::Way);
    }
}

/// A part for each stage, as wide as it has tasks.
fn bar(ui: &mut Ui, shown: &[(Stage, usize)]) {
    let total: usize = shown.iter().map(|(_, count)| count).sum();
    if total == 0 {
        return;
    }
    let p = Palette::of(ui);
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 10.0), Sense::hover());
    let room = rect.width() - 2.0 * (shown.len() - 1) as f32;
    let mut left = rect.left();
    for (stage, count) in shown {
        let wide = room * *count as f32 / total as f32;
        let part = Rect::from_min_size(pos2(left, rect.top()), vec2(wide, rect.height()));
        left += wide + 2.0;
        let round = CornerRadius::same(3);
        ui.painter().rect_filled(part, round, color_of(&p, *stage));
        if response.hover_pos().is_some_and(|at| part.contains(at)) {
            let tip = format!("{}: {count}", stage.word());
            response.clone().on_hover_text_at_pointer(tip);
        }
    }
}

fn key(ui: &mut Ui, stage: Stage, word: &str) {
    let p = Palette::of(ui);
    let font = theme::regular(theme::SMALL);
    let word = ui.painter().layout_no_wrap(word.into(), font, p.soft);
    let size = vec2(14.0 + word.size().x, 18.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let dot = Rect::from_center_size(rect.left_center() + vec2(4.5, 0.0), Vec2::splat(9.0));
    ui.painter()
        .rect_filled(dot, CornerRadius::same(3), color_of(&p, stage));
    let at = pos2(rect.left() + 14.0, rect.center().y - word.size().y / 2.0);
    ui.painter().galley(at, word, p.soft);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flow;

    #[test]
    fn a_time_says_how_long_it_is() {
        assert_eq!(lasts(3 * 3_600_000), "3 h");
        assert_eq!(day_of(13, 14, 20 * DAY), "the last 24 hours");
        assert_ne!(day_of(0, 14, 20 * DAY), day_of(1, 14, 20 * DAY));
        assert_eq!(flow::look(Stage::You).word, "You finish it");
    }
}
