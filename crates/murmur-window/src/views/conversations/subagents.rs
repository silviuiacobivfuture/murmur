//! The subagents of an agent below it in the list of chats: one line for all of them, and
//! if that is open, one for each.

use eframe::egui::{Id, Ui, UiBuilder, accesskit};
use murmur_core::{Address, Recipient};

use super::Line;
use crate::{
    app::{App, View},
    icons,
    kit::{self, Row, row},
    people,
    text::plural,
    theme::{self, Tone},
    views::subagents::{self, One},
};

pub const SWITCH: f32 = 32.0;
pub const HEIGHT: f32 = 48.0;
const INDENT: f32 = 32.0;

pub struct Count {
    all: usize,
    working: usize,
}

/// Adds what stands below an agent.
pub fn below(app: &App, with: &Recipient, lines: &mut Vec<Line>) {
    let Recipient::Agent(who) = with else { return };
    let Some((machine, agent)) = app.model.agent(who) else {
        return;
    };
    if people::other(machine).is_some() {
        return;
    }
    let all = subagents::all(machine, agent);
    if all.is_empty() {
        return;
    }
    let count = Count {
        all: all.len(),
        working: subagents::running(machine, agent),
    };
    lines.push(Line::Subagents(who.clone(), count));
    if app.driving.unfolded.contains(who) {
        let one = |one| Line::Subagent(who.clone(), Box::new(one));
        lines.extend(all.into_iter().map(one));
    }
}

fn indented<R>(ui: &mut Ui, height: f32, contents: impl FnOnce(&mut Ui) -> R) -> R {
    let mut place = ui.available_rect_before_wrap();
    place.min.x += INDENT;
    place.set_height(height);
    let inside = UiBuilder::new().max_rect(place);
    ui.scope_builder(inside, contents).inner
}

/// Returns whether it was pressed.
pub fn switch(app: &App, ui: &mut Ui, who: &Address, count: &Count) -> bool {
    let is_open = app.driving.unfolded.contains(who);
    let (title, tone) = match count.working {
        0 => {
            let all = plural(count.all as u64, "subagent", "subagents");
            (format!("{all}, ended"), Tone::Plain)
        }
        works => {
            let works = plural(works as u64, "subagent works", "subagents work");
            (works, Tone::Agent)
        }
    };
    let line = Row {
        id: Id::unique(("subagents below", who)),
        height: theme::pressable(ui, SWITCH),
        selected: false,
        bleed: 0.0,
        name: &format!("{title}, of {who}"),
    };
    let response = indented(ui, line.height, |ui| {
        row(ui, &line, |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let arrow = match is_open {
                true => icons::CARET_DOWN,
                false => icons::CARET_RIGHT,
            };
            kit::icon(ui, arrow, 14.0, Tone::Plain);
            kit::icon(ui, icons::TREE_STRUCTURE, 14.0, tone);
            let font = theme::regular(theme::SMALL);
            kit::text(ui, &title, font, Some(Tone::Plain));
        })
    });
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_expanded(is_open);
        node.add_action(accesskit::Action::Click);
    });
    response.clicked()
}

/// Returns whether it was pressed, which opens it as a chat.
pub fn show(app: &App, ui: &mut Ui, who: &Address, one: &One) -> bool {
    let (glyph, tone, state) = one.state();
    let title = one.title();
    let about = format!("{} · {state} · {}", one.kind(), one.took());
    let is_shown = app.view == View::Work && app.work.subagent.as_deref() == Some(one.id());
    let line = Row {
        id: Id::unique(("subagent below", who, one.id())),
        height: HEIGHT,
        selected: is_shown,
        bleed: 0.0,
        name: &format!("Subagent of {who}: {title}, {about}"),
    };
    let response = indented(ui, HEIGHT, |ui| {
        row(ui, &line, |ui| {
            kit::icon(ui, glyph, 16.0, tone);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.add_space(6.0);
                kit::text(ui, &title, theme::medium(theme::SMALL), None);
                kit::faint(ui, &about);
            });
        })
    });
    response.clicked()
}
