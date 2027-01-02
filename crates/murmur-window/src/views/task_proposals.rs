//! What agents propose that do not lead. The lead answers, or the Human in its place.

use eframe::egui::{Id, Ui};
use murmur_proto::{Judged, Proposal, Request, Sender, Status, TaskAct, TaskAsk};

use super::{home, home_rows};
use crate::{
    action::Action,
    app::App,
    icons,
    kit::{self, Button, Select},
    text::{self, plain_line},
    theme::{self, Tone},
};

const NOTE: &str = "Note for the agent";

fn open<'a>(status: &'a Status, project: Option<&'a str>) -> impl Iterator<Item = &'a Proposal> {
    status.proposals.iter().filter(move |one| {
        let of = one.project.as_deref();
        one.answer.is_none() && project.is_none_or(|key| of.is_none_or(|of| of == key))
    })
}

pub fn any(status: &Status, project: Option<&str>) -> bool {
    open(status, project).next().is_some()
}

pub fn show(app: &mut App, ui: &mut Ui, status: &Status, project: Option<&str>) {
    let all: Vec<_> = open(status, project).collect();
    let title = format!("Proposed by agents ({})", all.len());
    kit::section_title(ui, &title, |_| {});
    kit::note(
        ui,
        "These are no tasks yet. The lead answers each of them. You can also do it.",
    );
    home_rows::list(ui, |ui| {
        for proposal in all {
            ui.push_id(&proposal.key, |ui| line(app, ui, proposal));
        }
    });
    ui.add_space(home::AFTER);
}

/// The words of its button, and what is said once it worked.
fn judge(
    app: &mut App,
    one: &Proposal,
    (verdict, task): (Judged, Option<String>),
    note: String,
    said: &'static str,
) {
    let act = TaskAct::Judge {
        proposal: one.key.clone(),
        verdict,
        task,
        note,
    };
    let ask = TaskAsk::Act {
        from: Sender::User,
        act,
        // The Human saw it, and decides.
        sure: true,
    };
    let action = Action::Task {
        key: Some(one.key.clone()),
        said,
    };
    app.act(action, Request::Task(ask));
}

fn line(app: &mut App, ui: &mut Ui, one: &Proposal) {
    let by = one.by.as_ref().map(ToString::to_string);
    let what = match &one.about {
        Some(task) => format!("another text for {task}"),
        None => "a new task".into(),
    };
    let mut about = vec![by.unwrap_or_else(|| "An agent that left".into()), what];
    about.extend(one.project.clone());
    about.push(text::when(one.at, text::now()));
    about.push("waits for the lead".into());
    ui.horizontal_top(|ui| {
        kit::icon(ui, icons::CHAT_TEXT, theme::ICON, Tone::Agent);
        let title = plain_line(&one.title, 100);
        kit::text(ui, title, theme::medium(theme::BODY), None);
    });
    kit::note(ui, about.join(" · "));
    kit::text(ui, one.text.as_str(), theme::regular(theme::BODY), None);
    let is_busy =
        |action: &Action| matches!(action, Action::Task { key: Some(key), .. } if *key == one.key);
    let busy = app.is_pending(is_busy);
    let busy = busy.then_some("Your answer is on its way");
    let blocked = app.model.blocked().or(busy);
    let typed = app.board.noted.take();
    let (mine, others) = match typed {
        Some((key, note)) if key == one.key => (Some(note), None),
        others => (None, others),
    };
    app.board.noted = others;
    answers(app, ui, one, mine, blocked);
}

/// Without a note, one press answers. A refusal needs a note, and the others can have one.
fn answers(
    app: &mut App,
    ui: &mut Ui,
    one: &Proposal,
    mut noted: Option<String>,
    blocked: Option<&'static str>,
) {
    let (word, verdict, said) = match one.about {
        Some(_) => ("Change the task", Judged::Changed, "Changed the task as in"),
        None => ("Add it as a task", Judged::Added, "Added the task of"),
    };
    // Those that are open, except the one whose text it wants to change.
    let about = one.about.as_deref();
    let all = app.tasks().iter().filter(|task| task.state.is_open());
    let tasks: Vec<_> = all
        .filter(|task| Some(task.key.as_str()) != about)
        .map(|task| (task.key.clone(), plain_line(&task.title, 80)))
        .collect();
    let none = tasks.is_empty().then_some("There is no open task");
    if let Some(note) = &mut noted {
        kit::text(ui, NOTE, theme::medium(theme::BODY), None);
        kit::lines_field(ui, Id::unique(("note", &one.key)), NOTE, note, 2);
        kit::note(
            ui,
            "A refusal needs it. With the others you can leave it empty.",
        );
    }
    let note = noted.as_deref().map(str::trim).unwrap_or_default();
    let note = note.to_owned();
    let mut chosen = None;
    kit::controls(ui, |ui| {
        let yes = Button::new(word).icon(icons::CHECK).primary();
        if ui.add(yes.blocked(blocked)).clicked() {
            chosen = Some((verdict, None, said));
        }
        if noted.is_some() {
            let empty = note.is_empty().then_some("Write the note first");
            let no = Button::new("Refuse it").icon(icons::X);
            if ui.add(no.blocked(blocked.or(empty))).clicked() {
                chosen = Some((Judged::Refused, None, "Refused the proposal"));
            }
        } else {
            let refuse = ui.add(Button::new("Refuse").blocked(blocked));
            let write = ui.add(Button::new("Add a note").blocked(blocked));
            if refuse.clicked() || write.clicked() {
                noted = Some(String::new());
            }
        }
        let join = Select {
            id: "join",
            name: "Join it with a task that is there",
            word: "Join",
            blocked: blocked.or(none),
        };
        let joined = join.show(ui, &tasks, None);
        if let Some((key, _)) = joined.and_then(|at| tasks.get(at)) {
            chosen = Some((Judged::Joined, Some(key.clone()), "Joined with a task:"));
        }
        if noted.is_some() && ui.add(Button::new("Not now")).clicked() {
            noted = None;
        }
    });
    match chosen {
        Some((verdict, task, said)) => judge(app, one, (verdict, task), note, said),
        None => {
            if let Some(note) = noted {
                app.board.noted = Some((one.key.clone(), note));
            }
        }
    }
}

/// Those that have an answer, above the tasks that are over.
pub fn answered(app: &App, ui: &mut Ui, project: Option<&str>) {
    let all = app.board.answered.iter().filter(|one| {
        let of = one.project.as_deref();
        project.is_none_or(|key| of.is_none_or(|of| of == key))
    });
    let all: Vec<_> = all.collect();
    if all.is_empty() {
        return;
    }
    let title = format!("Proposals with an answer ({})", all.len());
    kit::section_title(ui, &title, |_| {});
    home_rows::list(ui, |ui| {
        for one in all {
            let Some(answer) = &one.answer else {
                continue;
            };
            kit::text(
                ui,
                plain_line(&one.title, 100),
                theme::medium(theme::BODY),
                None,
            );
            let by = one.by.as_ref().map(ToString::to_string);
            let by = by.unwrap_or_else(|| "An agent that left".into());
            let when = text::when(answer.at, text::now());
            kit::note(ui, format!("{by} · It {} · {when}", answer.words()));
            if !answer.note.is_empty() {
                kit::text(
                    ui,
                    text::clean(&answer.note),
                    theme::regular(theme::BODY),
                    None,
                );
            }
        }
    });
    ui.add_space(home::AFTER);
}
