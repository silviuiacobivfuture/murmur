//! What was decided and changed: by whom, on which machine, and why.

use eframe::egui::{Id, Label, TextFormat, Ui, text::LayoutJob};
use murmur_proto::{PastBy, PastKind, PastLine};

use super::APART;
use crate::{
    app::App,
    icons,
    kit::{self, Button, Select, Tall, icon_button_if},
    overlays,
    text::{self, one_line, unmarked},
    theme::{self, Actor, Palette, Tone},
};

const fn about(kind: PastKind) -> &'static str {
    match kind {
        PastKind::Decision => "What somebody allowed, refused, answered or finished",
        PastKind::Task => "What happened to tasks",
        PastKind::Agent => "Who leads, policies, and agents that left",
        PastKind::Room => "Its machines, people and settings",
    }
}

pub fn show(app: &mut App, ui: &mut Ui) {
    if app.seek.lines.is_none() && app.seek.problem.is_none() {
        app.load_past(None);
    }
    let is_loading = app.seek.is_loading();
    let busy = is_loading.then_some("It is loading");
    let blocked = app.model.blocked().or(busy);
    filter(app, ui, blocked);
    if let Some(problem) = app.seek.problem.clone() {
        let title = "The history was not loaded";
        kit::text(ui, title, theme::bold(theme::BODY), None);
        overlays::failure_lines(ui, &problem);
        if ui.add(Button::new("Try again")).clicked() {
            app.load_past(None);
        }
    }
    let Some(lines) = app.seek.lines.clone() else {
        if app.seek.problem.is_none() {
            kit::loading(ui, "Loading the history");
        }
        return;
    };
    let more = app.seek.more;
    if lines.is_empty() && more.is_none() {
        let help = match app.seek.kind {
            _ if app.seek.agent.is_some() => "This agent did nothing of this kind in this room.",
            Some(_) => "Nothing of this kind has happened in this room.",
            None => "What you allow, answer and change in this room is listed here.",
        };
        return kit::empty(ui, icons::CLOCK, "Nothing yet", help);
    }
    kit::column(ui, "past", theme::WIDEST, |ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        let now = text::now();
        let day = |line: &PastLine| text::day_name(line.at.millis, now);
        for some in lines.chunk_by(|one, next| day(one) == day(next)) {
            kit::section_title(ui, &day(&some[0]), |_| {});
            for one in some {
                line(app, ui, one);
            }
            ui.add_space(APART);
        }
        let Some(more) = more else {
            kit::small(ui, "This is the beginning of what is kept.");
            return;
        };
        let label = if is_loading {
            "Loading"
        } else {
            "Show what was before"
        };
        if ui.add(Button::new(label).blocked(blocked)).clicked() {
            app.load_past(Some(more));
        }
    });
}

fn filter(app: &mut App, ui: &mut Ui, blocked: Option<&str>) {
    let mut options = vec![("All".to_owned(), String::new())];
    options.extend(PastKind::ALL.map(|kind| (kind.word().to_owned(), about(kind).to_owned())));
    let kind = app.seek.kind;
    let now = PastKind::ALL.iter().position(|one| Some(*one) == kind);
    let now = now.map_or(0, |at| at + 1);
    let word = format!("Show: {}", options[now].0);
    kit::controls(ui, |ui| {
        let select = Select {
            id: "past-kind",
            name: &word,
            word: &word,
            blocked: None,
        };
        if let Some(chosen) = select.show(ui, &options, Some(now)) {
            let kind = chosen.checked_sub(1).map(|at| PastKind::ALL[at]);
            app.seek.choose(kind, app.seek.agent.clone());
        }
        by_agent(app, ui);
        if icon_button_if(ui, icons::ARROWS_CLOCKWISE, "Read it again", blocked).clicked() {
            app.load_past(None);
        }
    });
}

/// What one agent did.
fn by_agent(app: &mut App, ui: &mut Ui) {
    let mut agents: Vec<_> = app.model.agents().collect();
    // One that left did something too.
    agents.extend(app.seek.agent.clone());
    agents.sort();
    agents.dedup();
    let mut options = vec![("Everybody".to_owned(), String::new())];
    options.extend(
        agents
            .iter()
            .map(|agent| (agent.to_string(), String::new())),
    );
    let now = agents
        .iter()
        .position(|one| Some(one) == app.seek.agent.as_ref());
    let now = now.map_or(0, |at| at + 1);
    let word = format!("By: {}", options[now].0);
    let select = Select {
        id: "past-agent",
        name: &word,
        word: &word,
        blocked: None,
    };
    if let Some(chosen) = select.show(ui, &options, Some(now)) {
        let agent = chosen.checked_sub(1).map(|at| agents[at].clone());
        app.seek.choose(app.seek.kind, agent);
    }
}

fn line(app: &mut App, ui: &mut Ui, one: &PastLine) {
    let (glyph, tone) = match one.kind {
        PastKind::Decision => (icons::HAND_PALM, Tone::Accent),
        PastKind::Task => (icons::CHECK_SQUARE, Tone::Agent),
        PastKind::Agent => (icons::ROBOT, Tone::Plain),
        PastKind::Room => (icons::STACK, Tone::Plain),
    };
    let who = match &one.by {
        PastBy::You => "You".to_owned(),
        PastBy::Murmur => "murmur".into(),
        PastBy::Agent { agent } => app.model.title(agent),
        PastBy::Other { name } => match one_line(name, 40) {
            none if none.is_empty() => "Somebody".into(),
            name => name,
        },
    };
    let what = text::plain_line(&one.what, 240);
    let mut said = vec![format!("{who} {what}")];
    let when = text::when(one.at.millis, text::now());
    let mut where_ = format!("{when} · on {}", one.machine);
    if let Some(task) = &one.task {
        where_ += &format!(" · {task}");
    }
    said.push(where_.clone());
    let contents = |ui: &mut Ui| {
        let p = Palette::of(ui);
        let color = match one.by {
            PastBy::Other { .. } => p.actor(Actor::Guest),
            _ => p.text,
        };
        let mut job = LayoutJob::default();
        job.wrap.max_width = ui.available_width();
        let format = |font, color| TextFormat::simple(font, color);
        job.append(&who, 0.0, format(theme::medium(theme::BODY), color));
        job.append(
            &format!(" {what}"),
            0.0,
            format(theme::regular(theme::BODY), p.text),
        );
        ui.add(Label::new(job).selectable(false));
        if !one.note.is_empty() {
            let note = format!("“{}”", unmarked(&one.note));
            let font = theme::regular(theme::BODY);
            let mut job = LayoutJob::simple(note, font, p.soft, ui.available_width());
            job.wrap.max_rows = 2;
            ui.add(Label::new(job).selectable(false));
        }
        kit::small(ui, &where_).on_hover_text(text::exact(one.at.millis));
        if one.unproven {
            let word = "Without the PIN, so perhaps by a program";
            kit::sign(ui, icons::WARNING, word, Tone::Warn);
        }
    };
    let row = Tall {
        id: Id::unique(("past", one.id)),
        name: &said.join(", "),
        glyph: Some((glyph, tone)),
        leads: one.task.is_some(),
    };
    let Some(task) = &one.task else {
        // It leads nowhere, so it is no row that can be pressed.
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            kit::icon(ui, glyph, theme::ICON_LIST, tone);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                contents(ui);
                ui.add_space(8.0);
            });
        });
        return;
    };
    if kit::tall_row(ui, &row, contents).clicked() {
        let room = app.here();
        app.open_task(ui.ctx(), &room, task);
    }
}
