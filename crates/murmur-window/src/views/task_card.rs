//! A task that only the Human can let go on, in the Inbox, and what starts when its
//! buttons are pressed.

use eframe::egui::{Label, RichText, Ui};
use murmur_proto::{Mark, Request, TaskAct, TaskAsk, TaskInfo, TaskWish};

use super::{task_acts::Act, tasks::title};
use crate::{
    action::Action,
    app::App,
    board, icons,
    kit::{self, Button},
    overlays::{Overlay, task::TaskSheet},
    text,
    theme::{self, Tone},
};

/// Why nothing can be done to a task now.
pub fn blocked(app: &App, room: &str, key: &str) -> Option<&'static str> {
    let is_busy = app.is_pending_in(
        room,
        |action| matches!(action, Action::Task { key: Some(busy), .. } if busy == key),
    );
    let busy = is_busy.then_some("Your answer is on its way");
    app.model.blocked().or(busy)
}

/// Does it at once, or asks first for what it needs.
pub fn start(app: &mut App, room: &str, task: &TaskInfo, act: Act) {
    if act.words().is_some() || act.needs_agent() {
        app.overlay = Some(Overlay::Task(Box::new(TaskSheet::about(act, task, room))));
    } else if let Some(mut ask) = act.ask(&task.key, "", None, false) {
        // The daemon refuses it if that is not what it says any more.
        if let TaskAsk::Act {
            act: TaskAct::Allow { text, .. },
            ..
        } = &mut ask
        {
            *text = Some(task.seen.clone());
        }
        let action = Action::Task {
            key: Some(task.key.clone()),
            said: act.done(),
        };
        app.act_in(room, action, Request::Task(ask));
    }
}

/// What the Human is asked, and why.
fn asks(task: &TaskInfo, wish: TaskWish) -> String {
    let has = |mark: &Mark| task.marks.contains(mark);
    let place = &task.place;
    match wish {
        TaskWish::Refused => board::refusal(task),
        TaskWish::Allow if has(&Mark::Rewritten) => {
            "Somebody else changed this task in Plane after you allowed it. Read it again: your \
             agents do what it says."
                .into()
        }
        TaskWish::Allow if has(&Mark::Foreign) => {
            "Somebody else wrote this task in Plane. Read it first: your agents do what it says."
                .into()
        }
        TaskWish::Allow => format!(
            "{} Read it first. Your agents begin once you allow it.",
            board::why_risky(place)
        ),
        TaskWish::Finish if place.goal => {
            "All of its tasks are done. Look at the whole, and finish it or say what is missing."
                .into()
        }
        TaskWish::Finish => {
            let why = match place.careful {
                Some(_) => format!("{} So only you finish it.", board::why_risky(place)),
                None => "The work is done.".into(),
            };
            format!("{why} Look at the result, and finish it or say what is missing.")
        }
    }
}

/// A task that only the Human can let go on.
pub fn show(app: &mut App, ui: &mut Ui, room: &str, task: &TaskInfo, wish: TaskWish) {
    let (yes, no) = match wish {
        TaskWish::Allow => (Act::Allow, Some((Act::Cancel, "Cancel it"))),
        TaskWish::Finish => (Act::Accept, Some((Act::GiveBack, "Give back"))),
        TaskWish::Refused => (Act::PutAway, None),
    };
    let words = asks(task, wish);
    kit::block(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 12.0;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            kit::icon(ui, icons::CHECK_SQUARE, theme::ICON_CARD, Tone::Warn);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                let words = RichText::new(title(task, wish)).font(kit::strong(ui));
                ui.add(Label::new(words).wrap());
                let time = text::when(task.since, text::now());
                kit::faint(ui, format!("{} · {time}", task.key));
            });
        });
        kit::note(ui, words);
        if let Some(worker) = &task.worker {
            kit::line(ui, 20.0, |ui| {
                let word = match wish {
                    TaskWish::Allow => "For",
                    TaskWish::Finish => "Done by",
                    TaskWish::Refused => "Its agent is",
                };
                kit::faint(ui, word);
                let named = app.named_in(room, worker);
                kit::agent_name(ui, &named, theme::regular(theme::BODY), "");
            });
        }
        let blocked = blocked(app, room, &task.key);
        kit::controls(ui, |ui| {
            let look = Button::new("Look at it").primary();
            if ui.add(look.blocked(app.cannot_go(room))).clicked() {
                app.open_task(ui.ctx(), room, &task.key);
            }
            for (act, word) in [Some((yes, yes.word(task.state))), no]
                .into_iter()
                .flatten()
            {
                let button = Button::new(word).icon(act.icon()).blocked(blocked);
                // The card that was here before may have been meant.
                if ui.add(button).clicked() && !app.inbox.is_settling() {
                    start(app, room, task, act);
                }
            }
        });
    });
}
