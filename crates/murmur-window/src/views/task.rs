//! One task: what it says, who works on it, what happened, and what can be done.

use eframe::egui::{Align, Label, Layout, Rect, RichText, Ui, Vec2};
use murmur_core::{Address, Recipient};
use murmur_proto::{Finisher, Mark, Task, TaskInfo, TaskPart, TaskState, TaskStep};

use super::{home, task_acts, task_card, tasks};
use crate::{
    app::{App, View},
    board, icons,
    kit::{self, Button, Entry, icon_button},
    overlays,
    text::{self, clean, one_line},
    theme::{self, Palette, Tone},
};

/// How tall the buttons at the bottom of a small window are, with their edge.
const BELOW: f32 = 61.0;

pub fn show(app: &mut App, ui: &mut Ui) {
    let Some(key) = app.board.key.clone() else {
        return app.go(View::Tasks);
    };
    app.read_task(&key);
    let known = app.tasks().iter().find(|task| task.key == key).cloned();
    let read = app.board.task.clone().filter(|task| task.info.key == key);
    let Some(mut task) = known.or_else(|| read.as_ref().map(|task| task.info.clone())) else {
        top(app, ui, &key, None);
        match app.board.failure.clone() {
            Some(failure) => overlays::failure_lines(ui, &failure),
            None => kit::loading(ui, "Loading the task"),
        }
        return;
    };
    // A yes is for the text below, also if a newer one could not be read yet.
    if let Some(read) = &read {
        task.seen.clone_from(&read.info.seen);
    }
    let url = read.as_ref().and_then(|read| read.url.as_deref());
    top(app, ui, &key, Some((&task, url)));
    let small = theme::is_small(ui);
    let mut place = ui.available_rect_before_wrap();
    if small {
        place.max.y -= BELOW;
    }
    ui.scope_builder(eframe::egui::UiBuilder::new().max_rect(place), |ui| {
        kit::column(ui, "task", theme::WIDEST, |ui| {
            ui.spacing_mut().item_spacing.y = 12.0;
            title(app, ui, &task);
            for mark in board::marks(&task) {
                notice(app, ui, &task, &mark);
            }
            if !small {
                kit::controls(ui, |ui| acts(app, ui, &task));
            }
            if let Some(failure) = &app.board.failure {
                overlays::failure_lines(ui, failure);
            }
            if let Some(read) = &read {
                whole(app, ui, read);
            }
            others(app, ui, &task);
        });
    });
    if small {
        kit::divider(ui);
        kit::controls(ui, |ui| acts(app, ui, &task));
    }
}

fn top(app: &mut App, ui: &mut Ui, key: &str, task: Option<(&TaskInfo, Option<&str>)>) {
    let height = if theme::is_small(ui) { 44.0 } else { 36.0 };
    kit::line(ui, height, |ui| {
        if icon_button(ui, icons::ARROW_LEFT, "Back (Esc)").clicked() {
            app.go_back();
        }
        kit::right(ui, |ui| {
            if let Some((_, Some(url))) = task {
                outside(ui, "Open in Plane", url);
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                kit::text(ui, key, theme::bold(theme::BODY), None);
                if let Some((task, _)) = task {
                    kit::faint(ui, format!("@{}", task.team));
                }
            });
        });
    });
}

/// A page of another server, for the browser. Only what it can open safely is a
/// link.
pub fn outside(ui: &mut Ui, word: &str, url: &str) {
    if (url.starts_with("https://") || url.starts_with("http://"))
        && ui.add(Button::new(word).tip(url)).clicked()
    {
        ui.ctx().open_url(eframe::egui::OpenUrl::new_tab(url));
    }
}

fn title(app: &App, ui: &mut Ui, task: &TaskInfo) {
    let is_tight = kit::is_tight(ui);
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        let words = one_line(&task.title, 200);
        let words = RichText::new(words).font(theme::bold(theme::TITLE));
        ui.add(Label::new(words).wrap());
        ui.horizontal_wrapped(|ui| {
            let look = tasks::state(task.state);
            kit::badge(ui, look.icon, &look.word, look.tone);
            match &task.worker {
                Some(worker) => name(app, ui, worker),
                None => {
                    kit::faint(ui, "No agent has it yet");
                }
            }
            if let Some(reviewer) = task.reviewer.as_ref().filter(|_| !is_tight) {
                reviewed_by(app, ui, reviewer);
            }
            if !task.sent {
                let tip = "murmur sends the last change as soon as Plane answers";
                kit::badge(ui, icons::CLOCK, "Not in Plane yet", Tone::Warn).on_hover_text(tip);
            }
        });
        // A line of its own on a phone, so that the name stays together.
        if let Some(reviewer) = task.reviewer.as_ref().filter(|_| is_tight) {
            ui.horizontal(|ui| reviewed_by(app, ui, reviewer));
        }
    });
}

fn reviewed_by(app: &App, ui: &mut Ui, reviewer: &Address) {
    kit::faint(ui, "reviewed by");
    name(app, ui, reviewer);
}

fn name(app: &App, ui: &mut Ui, who: &Address) {
    let named = app.model.named(who);
    kit::agent_name(ui, &named, theme::medium(theme::BODY), "");
}

/// Why it does not go on, with the way to the agent if that helps.
fn notice(app: &mut App, ui: &mut Ui, task: &TaskInfo, mark: &board::Marked) {
    let p = Palette::of(ui);
    let (color, tone) = match mark.is_yours {
        true => (p.warn, Tone::Warn),
        false => (p.soft, Tone::Plain),
    };
    let is_about = matches!(
        mark.mark,
        Mark::NeedsFinish
            | Mark::Foreign
            | Mark::Rewritten
            | Mark::Waits { .. }
            | Mark::AgentAway
            | Mark::Refused { .. }
    );
    let answers = matches!(mark.mark, Mark::AsksYou | Mark::NeedsYes);
    let title = match mark.mark {
        Mark::Waits { .. } => "It waits",
        _ => &mark.word,
    };
    kit::notice(ui, color, |ui| {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            kit::icon(ui, mark.glyph, theme::ICON_LIST, tone);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                kit::text(ui, title, theme::bold(theme::BODY), None);
                kit::note(ui, &mark.about);
            });
        });
        let Some(worker) = task.worker.as_ref().filter(|_| !is_about) else {
            return;
        };
        let word = if answers { "Answer" } else { "Write to it" };
        if ui.add(Button::new(word)).clicked() {
            match answers {
                true => app.go(View::Home),
                false => app.open(Recipient::Agent(worker.clone())),
            }
        }
    });
}

/// The two that fit best, and a menu with the others.
fn acts(app: &mut App, ui: &mut Ui, task: &TaskInfo) {
    let room = app.here();
    let blocked = task_card::blocked(app, &room, &task.key);
    let all = task_acts::acts_of(task);
    let (first, more) = all.split_at(all.len().min(2));
    let mut chosen = None;
    let wide = theme::is_small(ui).then(|| {
        let menu = if more.is_empty() {
            0.0
        } else {
            theme::control(ui) + theme::GAP
        };
        let gaps = theme::GAP * (first.len() - 1) as f32;
        (ui.available_width() - menu - gaps) / first.len() as f32
    });
    for (index, act) in first.iter().enumerate() {
        let mut button = Button::new(act.word(task.state)).icon(act.icon());
        if index == 0 {
            button = button.primary();
        }
        let button = button.blocked(blocked);
        let pressed = match wide {
            // Side by side over the whole width, for a thumb.
            Some(width) => {
                let size = Vec2::new(width, theme::control(ui));
                let pressed = ui.allocate_ui(size, |ui| ui.add(button.wide()));
                pressed.inner
            }
            None => ui.add(button),
        };
        if pressed.clicked() {
            chosen = Some(*act);
        }
    }
    if !more.is_empty() {
        let entries: Vec<_> = more
            .iter()
            .map(|act| Entry {
                glyph: act.icon(),
                name: act.word(task.state),
                about: act.about(),
                blocked,
            })
            .collect();
        chosen = chosen.or(kit::action_menu(ui, "task-more", "More", &entries).map(|n| more[n]));
    }
    if let Some(act) = chosen {
        task_card::start(app, &room, task, act);
    }
}

fn part(ui: &mut Ui, title: &str, contents: impl FnOnce(&mut Ui)) {
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 8.0;
        home::part(ui, title, |_| {});
        kit::card(ui, contents);
    });
}

fn body(ui: &mut Ui, words: &str) {
    let words = RichText::new(clean(words)).font(theme::regular(theme::BODY));
    let words = crate::herdr::look::lined(words.color(Palette::of(ui).text));
    ui.add(Label::new(words).wrap().selectable(true));
}

fn whole(app: &App, ui: &mut Ui, task: &Task) {
    if !task.result.is_empty() {
        part(ui, "Result", |ui| body(ui, &task.result));
    }
    part(ui, "What it says", |ui| {
        body(
            ui,
            match task.text.as_str() {
                "" => "Nothing more than its title.",
                text => text,
            },
        );
        if !task.written_by.is_empty() {
            let who = one_line(&task.written_by, 60);
            kit::faint(
                ui,
                format!("Plane says that {who} wrote it. That is not proven"),
            );
        }
    });
    if !task.steps.is_empty() {
        part(ui, "What happened", |ui| {
            ui.spacing_mut().item_spacing.y = 16.0;
            // Newest first.
            let mut above = None;
            for one in task.steps.iter().rev() {
                let icon = step(app, ui, one);
                if let Some(above) = above.replace(icon) {
                    let line = (icon.center().x, above.bottom() + 4.0..=icon.top() - 4.0);
                    let stroke = (1.0, Palette::of(ui).border);
                    ui.painter().vline(line.0, line.1, stroke);
                }
            }
        });
    }
}

/// Returns where its sign is. Plane does not say who did something there.
fn step(app: &App, ui: &mut Ui, step: &TaskStep) -> Rect {
    let look = tasks::state(step.state);
    let is_plane = step.by.is_none() && step.note == "In Plane";
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        let icon = kit::icon(ui, look.icon, theme::ICON_CARD, look.tone).rect;
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.horizontal_wrapped(|ui| {
                match (&step.by, step.part) {
                    (Some(by), _) => name(app, ui, by),
                    (None, part) => {
                        let who = match part {
                            _ if is_plane => "Somebody in Plane",
                            TaskPart::Human => "You",
                            TaskPart::Murmur => "murmur",
                            _ => "An agent that left",
                        };
                        kit::text(ui, who, theme::medium(theme::BODY), None);
                    }
                }
                let what = match clean(&step.what) {
                    nothing if nothing.is_empty() => look.word.to_string(),
                    what => what,
                };
                kit::faint(ui, format!("→ {what}"));
                let time = text::when(step.at, text::now());
                kit::faint(ui, time).on_hover_text(text::exact(step.at));
            });
            if !step.note.is_empty() && !is_plane {
                kit::note(ui, clean(&step.note));
            }
        });
        icon
    })
    .inner
}

/// What the others can do, so that nobody waits for something in vain.
fn others(app: &App, ui: &mut Ui, task: &TaskInfo) {
    let teams = app.task_teams();
    let team = teams.iter().find(|team| team.name == task.team);
    let settings = team.and_then(|team| team.settings.as_ref());
    let finisher = settings.map_or(Finisher::Reviewer, |settings| settings.finisher);
    let is_review = task.state == TaskState::Review;
    let lead = app.model.status.as_ref().and_then(|s| s.lead.clone());
    let can: Vec<_> = [
        (TaskPart::Worker, task.worker.clone()),
        (
            TaskPart::Reviewer,
            task.reviewer.clone().filter(|_| is_review),
        ),
        (TaskPart::Lead, lead),
    ]
    .into_iter()
    .filter_map(|(part, who)| {
        let can = task_acts::others_can(task.state, part, finisher);
        Some((who?, can)).filter(|(_, can)| !can.is_empty())
    })
    .collect();
    if can.is_empty() {
        return;
    }
    part(ui, "Who else can do something", |ui| {
        for (who, can) in can {
            ui.horizontal_wrapped(|ui| {
                name(app, ui, &who);
                let words = RichText::new(format!("can {can}")).font(theme::regular(theme::BODY));
                let words = words.color(Palette::of(ui).soft);
                ui.add(Label::new(words).wrap());
            });
        }
        if is_review && finisher == Finisher::Human {
            kit::note(
                ui,
                format!(
                    "Only you finish the tasks of @{}. You can change that in the team.",
                    task.team
                ),
            );
        }
    });
}
