//! The buttons of the page of a task.

use eframe::egui::{Ui, Vec2};
use murmur_proto::{Mark, TaskInfo};

use super::{
    task_acts::{self, Act},
    task_card,
};
use crate::{
    app::{App, View},
    icons,
    kit::{self, Button, Entry},
    overlays::{Overlay, task::TaskSheet, task_plan::Writes},
    theme,
};

/// What can be pressed, the main one first.
enum Press {
    Answer,
    Do(Act),
    Write(Writes),
}

/// The two that fit best, and a menu with the others.
pub fn show(app: &mut App, ui: &mut Ui, task: &TaskInfo) {
    let room = app.here();
    let blocked = task_card::blocked(app, &room, &task.key);
    let all = task_acts::acts_of(task);
    // Somebody has to say something first, so nothing else is offered as the way on.
    let is_question = !task.place.questions.is_empty();
    let is_goal = task.place.goal && all.first() == Some(&Act::Cancel);
    let count = match (is_question, is_goal) {
        (true, _) => 0,
        (_, true) => 1,
        _ => all.len().min(2),
    };
    let (first, rest) = all.split_at(count);
    let mut buttons: Vec<_> = is_question.then_some(Press::Answer).into_iter().collect();
    buttons.extend(first.iter().map(|act| Press::Do(*act)));
    let mut marks = task.marks.iter();
    let is_unmade = marks.any(|mark| matches!(mark, Mark::Refused { unmade: true, .. }));
    let writes = task.state.is_open() && !is_unmade && app.board.task.is_some();
    let writes = Writes::ALL.into_iter().filter(|_| writes);
    let mut more: Vec<_> = writes.map(Press::Write).collect();
    more.extend(rest.iter().map(|act| Press::Do(*act)));
    let mut chosen = None;
    let wide = theme::is_small(ui).then(|| {
        let menu = if more.is_empty() {
            0.0
        } else {
            theme::control(ui) + theme::GAP
        };
        let gaps = theme::GAP * buttons.len().saturating_sub(1) as f32;
        (ui.available_width() - menu - gaps) / buttons.len().max(1) as f32
    });
    let not_yet = task.place.not_ready.as_ref();
    let not_yet = not_yet.map(|why| format!("Not yet: {why}"));
    for (index, press) in buttons.into_iter().enumerate() {
        let mut button = match &press {
            Press::Do(act) => {
                let not_yet = not_yet.as_deref().filter(|_| *act == Act::Give);
                let word = act.word_for(task);
                let button = Button::new(word).blocked(blocked.or(not_yet));
                // On a phone there is no space for both.
                match wide.is_some_and(|width| width < 150.0) && word.len() > 12 {
                    true => button,
                    false => button.icon(act.icon()),
                }
            }
            _ => Button::new("Answer"),
        };
        if index == 0 && !is_goal {
            button = button.primary();
        }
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
            chosen = Some(press);
        }
    }
    if !more.is_empty() {
        let entries: Vec<_> = more
            .iter()
            .map(|one| {
                let is_give = matches!(one, Press::Do(Act::Give));
                let not_yet = not_yet.as_deref().filter(|_| is_give);
                entry(one, task, blocked.or(not_yet))
            })
            .collect();
        let place = kit::action_menu(ui, "task-more", "More", &entries);
        drop(entries);
        if let Some(place) = place {
            chosen = Some(more.swap_remove(place));
        }
    }
    match chosen {
        Some(Press::Answer) => app.go(View::Home),
        Some(Press::Do(act)) => task_card::start(app, &room, task, act),
        Some(Press::Write(what)) => {
            if let Some(read) = &app.board.task {
                let sheet = TaskSheet::write(what, task, &read.text, &room);
                app.overlay = Some(Overlay::Task(Box::new(sheet)));
            }
        }
        None => {}
    }
}

fn entry<'a>(press: &Press, task: &TaskInfo, blocked: Option<&'a str>) -> Entry<'a> {
    let (glyph, name, about) = match press {
        Press::Answer => (icons::HAND_PALM, "Answer", ""),
        Press::Do(act) => (act.icon(), act.word_for(task), act.about()),
        Press::Write(what) => (what.icon(), what.word(), what.about()),
    };
    Entry {
        glyph,
        name,
        about,
        blocked,
    }
}
