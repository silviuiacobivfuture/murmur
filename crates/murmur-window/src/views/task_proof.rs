//! The way that a task has gone, and what shows that its result is real.

use std::collections::BTreeMap;

use eframe::egui::{Label, RichText, Stroke, Ui, vec2};
use murmur_core::Address;
use murmur_proto::{Finisher, Mark, Preset, Stage, Task, TaskInfo, TaskState, TaskStep};

use super::task::{body, part};
use crate::{
    app::{App, View},
    flow, icons,
    kit::{self, Button},
    text::{self, clean, unmarked},
    theme::{self, Palette, Tone},
};

/// How long it was in each state until now, from what happened.
fn times(steps: &[TaskStep], now: u64) -> BTreeMap<Stage, u64> {
    let mut all = BTreeMap::new();
    for (index, step) in steps.iter().enumerate() {
        let until = steps.get(index + 1).map_or(now, |next| next.at);
        let stage = match step.state {
            TaskState::Later => Stage::Later,
            TaskState::ToDo => Stage::ToDo,
            TaskState::InWork => Stage::InWork,
            TaskState::Review => Stage::Review,
            TaskState::Done | TaskState::Cancelled => Stage::Done,
        };
        *all.entry(stage).or_default() += until.saturating_sub(step.at);
    }
    all
}

/// The stages with who does each and how long it took. Where it is now stands out.
pub fn way(app: &App, ui: &mut Ui, task: &TaskInfo, read: Option<&Task>) {
    let is_free = app
        .project(&task.project)
        .is_some_and(|one| one.level.preset == Preset::Off);
    if is_free || matches!(task.state, TaskState::Later | TaskState::Cancelled) {
        return;
    }
    let waits_for_you = task.marks.contains(&Mark::NeedsFinish);
    let finisher = app.model.settings().map(|now| now.finisher);
    let is_yours =
        waits_for_you || task.place.careful.is_some() || finisher == Some(Finisher::Human);
    let lead = app
        .model
        .status
        .as_ref()
        .and_then(|status| status.lead.clone());
    let name = |who: Option<&Address>, none: &str| {
        who.map_or_else(|| none.to_owned(), |who| app.model.title(who))
    };
    let reviewer = task.reviewer.as_ref().or(lead.as_ref());
    let mut all = vec![
        (Stage::ToDo, name(lead.as_ref(), "No lead")),
        (Stage::InWork, name(task.worker.as_ref(), "Nobody yet")),
        (Stage::Review, name(reviewer, "Nobody yet")),
    ];
    if is_yours {
        all.push((Stage::You, String::new()));
    }
    all.push((Stage::Done, String::new()));
    let now = match task.state {
        TaskState::Review if waits_for_you => Stage::You,
        _ => flow::stage_of(task),
    };
    let steps = read.map_or(&[][..], |read| &read.steps);
    let times = times(steps, text::now());
    let rounds = read.map_or(0, |read| read.rounds);
    let place = all.iter().position(|(stage, _)| *stage == now);
    let place = place.unwrap_or_default();
    let width = ui.available_width() / all.len() as f32;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        for (index, (stage, who)) in all.iter().enumerate() {
            let time = times.get(stage).filter(|time| **time > 0 && index <= place);
            let time = time.filter(|_| !matches!(stage, Stage::You | Stage::Done));
            let step = Step {
                stage: *stage,
                who,
                time: time.map(|time| text::span(0, *time)),
                went: index.cmp(&place),
                back: if *stage == Stage::Review { rounds } else { 0 },
                is_last: index + 1 == all.len(),
            };
            ui.allocate_ui(vec2(width, 0.0), |ui| {
                ui.set_width(width);
                ui.vertical(|ui| step.show(ui, width));
            });
        }
    });
}

struct Step<'a> {
    stage: Stage,
    who: &'a str,
    time: Option<String>,
    /// Whether it was before, is now or comes.
    went: std::cmp::Ordering,
    back: u8,
    is_last: bool,
}

impl Step<'_> {
    fn show(&self, ui: &mut Ui, width: f32) {
        let p = Palette::of(ui);
        let (is_past, is_now) = (self.went.is_lt(), self.went.is_eq());
        ui.spacing_mut().item_spacing.y = 1.0;
        let look = flow::look(self.stage);
        let (glyph, tone) = match (is_past, is_now) {
            (true, _) => (icons::CHECK_CIRCLE, Tone::Good),
            (_, true) => (look.icon, look.tone),
            _ => (look.icon, Tone::Plain),
        };
        let dot = kit::icon(ui, glyph, theme::ICON_CARD, tone).rect;
        if !self.is_last {
            let color = if is_past { p.good } else { p.selected };
            let to = dot.left() + width - 6.0;
            let line = Stroke::new(2.0, color);
            ui.painter()
                .hline(dot.right() + 6.0..=to, dot.center().y, line);
        }
        ui.add_space(3.0);
        ui.set_width(width - 6.0);
        let (font, color) = match is_now {
            true => (theme::bold(theme::SMALL), p.text),
            false if is_past => (theme::medium(theme::SMALL), p.text),
            false => (theme::medium(theme::SMALL), p.faint),
        };
        let word = RichText::new(look.word.as_ref()).font(font).color(color);
        ui.add(Label::new(word).wrap());
        let soft = if is_now || is_past { p.soft } else { p.faint };
        let small = theme::regular(theme::SMALL);
        if !self.who.is_empty() {
            kit::text_in(ui, self.who, small.clone(), soft).on_hover_text(self.who);
        }
        if let Some(time) = &self.time {
            kit::text_in(ui, time, small.clone(), soft);
        }
        if self.back > 0 {
            kit::text_in(ui, format!("Back {}×", self.back), small, p.bad);
        }
    }
}

/// Why nobody can begin it now, as murmur says it.
pub fn held(app: &mut App, ui: &mut Ui, task: &TaskInfo) {
    let Some(why) = &task.place.not_ready else {
        return;
    };
    if !task.state.is_open() {
        return;
    }
    let mut letters = why.chars();
    let first = letters.next().map(|one| one.to_uppercase().to_string());
    let words = format!("{}{}.", first.unwrap_or_default(), letters.as_str());
    kit::block(ui, |ui| {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            kit::icon(ui, icons::LOCK, theme::ICON_LIST, Tone::Plain);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                let title = "Nobody can begin it now";
                kit::text(ui, title, theme::bold(theme::BODY), None);
                kit::note(ui, words);
            });
        });
        if let Some(first) = task.place.after.first()
            && ui.add(Button::new(&format!("Open {first}"))).clicked()
        {
            let room = app.here();
            app.open_task(ui.ctx(), &room, first);
        }
    });
}

/// A sign and what is beside it, on as many lines as it needs.
fn with_sign(ui: &mut Ui, glyph: &str, tone: Tone, contents: impl FnOnce(&mut Ui)) {
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        kit::icon(ui, glyph, theme::ICON_CARD, tone);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            contents(ui);
        });
    });
}

fn strong(ui: &mut Ui, words: &str) {
    let words = RichText::new(unmarked(words)).font(theme::medium(theme::BODY));
    ui.add(Label::new(words.color(Palette::of(ui).text)).wrap());
}

/// What the reviewer tried for each point, and how the command of the project ended.
pub fn proof(ui: &mut Ui, task: &Task) {
    if task.proof.points.is_empty() && task.program.is_none() {
        return;
    }
    part(ui, "Proof", |ui| {
        ui.spacing_mut().item_spacing.y = 16.0;
        for one in &task.proof.points {
            with_sign(ui, icons::CHECK_CIRCLE, Tone::Good, |ui| {
                strong(ui, &one.point);
                kit::small(ui, "The reviewer tried it");
                kit::note(ui, unmarked(&one.tried));
            });
        }
        let Some(program) = &task.program else { return };
        let (glyph, tone, title) = match program.passed {
            Some(_) => (
                icons::CHECK_CIRCLE,
                Tone::Good,
                "The check command ended well",
            ),
            None => (
                icons::WARNING,
                Tone::Warn,
                "murmur did not see the check command end well",
            ),
        };
        with_sign(ui, glyph, tone, |ui| {
            strong(ui, title);
            let command = RichText::new(clean(&program.command)).monospace();
            ui.add(Label::new(command).wrap().selectable(true));
            let at = program.passed.unwrap_or(program.at);
            kit::small(ui, text::when(at, text::now())).on_hover_text(text::exact(at));
        });
    });
}

/// What the Human was asked about it.
pub fn answers(app: &mut App, ui: &mut Ui, task: &Task) {
    if task.answers.is_empty() {
        return;
    }
    part(ui, "Questions", |ui| {
        ui.spacing_mut().item_spacing.y = 16.0;
        for one in &task.answers {
            let (glyph, tone) = match one.answer {
                Some(_) => (icons::CHECK, Tone::Good),
                None => (icons::HAND_PALM, Tone::Warn),
            };
            with_sign(ui, glyph, tone, |ui| {
                strong(ui, &one.ask);
                match &one.answer {
                    Some(answer) => body(ui, answer),
                    None => {
                        kit::note(ui, "Waits for your answer.");
                        if ui.add(Button::new("Answer").small()).clicked() {
                            app.go(View::Home);
                        }
                    }
                }
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use murmur_proto::TaskPart;

    #[test]
    fn a_state_counts_all_the_time_in_it() {
        let step = |at, state| TaskStep {
            at,
            by: None,
            part: TaskPart::Human,
            state,
            what: String::new(),
            note: String::new(),
        };
        let steps = [
            step(10, TaskState::InWork),
            step(30, TaskState::Review),
            step(35, TaskState::InWork),
        ];
        let all = times(&steps, 50);
        assert_eq!(all.get(&Stage::InWork), Some(&35));
        assert_eq!(all.get(&Stage::Review), Some(&5));
    }
}
